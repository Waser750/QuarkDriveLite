//! WebView2 rewrites http://preview.localhost/<token> to a custom scheme.
//! No TCP listener is opened, and non-media content is only available via IPC.
use super::{Drive, Ordering};
use quark_core::preview::Part;
use tauri::{
    http::{header, Method, Request, Response},
    Manager, UriSchemeContext, UriSchemeResponder, Wry,
};

fn response(part: Part) -> Response<Vec<u8>> {
    let mut builder = Response::builder()
        .status(part.status)
        .header(header::CONTENT_TYPE, part.mime)
        .header(header::CONTENT_LENGTH, part.length)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "Content-Range, Accept-Ranges")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("Content-Security-Policy", "default-src 'none'; sandbox")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "http://tauri.localhost");
    if let Some(value) = part.content_range {
        builder = builder.header(header::CONTENT_RANGE, value);
    }
    builder.body(part.bytes).unwrap_or_default()
}

fn media_request(req: &Request<Vec<u8>>) -> Result<(&str, Option<&str>, bool), u16> {
    let uri = req.uri();
    let token = uri.path().strip_prefix('/').ok_or(404u16)?;
    if uri.scheme_str() != Some("preview")
        || uri.authority().map(|a| a.as_str()) != Some("localhost")
        || uri.query().is_some()
        || token.len() != 32
        || !token.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(404);
    }
    if req.method() != Method::HEAD && req.method() != Method::GET {
        return Err(405);
    }
    let mut ranges = req.headers().get_all(header::RANGE).iter();
    let range = ranges.next().map(|v| v.to_str()).transpose().map_err(|_| 416u16)?;
    if ranges.next().is_some() {
        return Err(416);
    }
    Ok((token, range, req.method() == Method::HEAD))
}

pub fn serve(ctx: UriSchemeContext<'_, Wry>, req: Request<Vec<u8>>, send: UriSchemeResponder) {
    let core = ctx.app_handle().try_state::<Drive>()
        .filter(|state| ctx.webview_label() == "main" && !state.closing.load(Ordering::Acquire))
        .map(|state| state.core.clone());
    let Some(core) = core else {
        send.respond(response(Part::error(404)));
        return;
    };
    tauri::async_runtime::spawn(async move {
        let part = match media_request(&req) {
            Ok((token, range, head)) => core.original_media_part(token, range, head).await,
            Err(status) => Part::error(status),
        };
        send.respond(response(part));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_is_scoped_to_media_tickets() {
        let id = "abcdef1234567890abcdef1234567890";
        let path = format!("preview://localhost/{id}");
        let req = Request::get(&path).header("Range", "bytes=512-").body(vec![]).unwrap();
        assert_eq!(media_request(&req), Ok((id, Some("bytes=512-"), false)));
        let head = Request::head(&path).body(vec![]).unwrap();
        assert_eq!(media_request(&head), Ok((id, None, true)));
        let post = Request::post(&path).body(vec![]).unwrap();
        assert_eq!(media_request(&post), Err(405));
        let duplicate = Request::get(&path).header("Range", "bytes=0-")
            .header("Range", "bytes=5-").body(vec![]).unwrap();
        assert_eq!(media_request(&duplicate), Err(416));
        for uri in [format!("{path}?q=1"), format!("{path}/x"), format!("preview://other/{id}")] {
            assert_eq!(media_request(&Request::get(uri).body(vec![]).unwrap()), Err(404));
        }
    }

    #[test]
    fn head_response_preserves_range_and_no_store() {
        let part = Part {
            status: 206,
            mime: "audio/mpeg",
            content_range: Some("bytes 4-12/30".into()),
            length: 9,
            bytes: vec![],
        };
        let head = response(part);
        assert_eq!(head.status(), 206);
        assert_eq!(head.headers()["content-length"], "9");
        assert_eq!(head.headers()["content-range"], "bytes 4-12/30");
        assert_eq!(head.headers()["cache-control"], "no-store");
        assert!(head.body().is_empty());
    }
}
