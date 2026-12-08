use anyhow::Result;
use axum::body::Body;
use axum::Router;
use http_body_util::BodyExt;
use std::borrow::Cow;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon, WindowBuilder};
use tower::ServiceExt;
use wry::{WebContext, WebViewBuilder};

/// Dispatches an in-process custom-protocol request (`voad://localhost/...`)
/// directly into the Axum router in memory — zero TCP sockets, zero ports.
pub async fn dispatch_in_process(
    router: Router,
    request: wry::http::Request<Vec<u8>>,
) -> wry::http::Response<Cow<'static, [u8]>> {
    let path_and_query = request
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("/");

    let mut req_builder = axum::http::Request::builder()
        .method(request.method().as_str())
        .uri(path_and_query);

    for (name, value) in request.headers() {
        req_builder = req_builder.header(name.as_str(), value.as_bytes());
    }

    let axum_req = match req_builder.body(Body::from(request.into_body())) {
        Ok(r) => r,
        Err(e) => {
            return wry::http::Response::builder()
                .status(500)
                .header("content-type", "text/plain; charset=utf-8")
                .body(Cow::Owned(format!("Invalid in-process request: {e}").into_bytes()))
                .unwrap();
        }
    };

    let axum_resp = match router.oneshot(axum_req).await {
        Ok(r) => r,
        Err(never) => match never {},
    };

    let status = axum_resp.status().as_u16();
    let headers = axum_resp.headers().clone();
    let body_bytes = match axum_resp.into_body().collect().await {
        Ok(collected) => collected.to_bytes().to_vec(),
        Err(e) => format!("Failed reading response body: {e}").into_bytes(),
    };

    let mut resp_builder = wry::http::Response::builder().status(status);
    for (name, value) in headers.iter() {
        resp_builder = resp_builder.header(name.as_str(), value.as_bytes());
    }

    resp_builder
        .body(Cow::Owned(body_bytes))
        .unwrap_or_else(|_| {
            wry::http::Response::builder()
                .status(500)
                .body(Cow::Borrowed(b"Internal response build error" as &[u8]))
                .unwrap()
        })
}

fn build_app_icon() -> Option<Icon> {
    let n: usize = 32;
    let mut rgba = Vec::with_capacity(n * n * 4);
    let nf = n as f32;
    for y in 0..n {
        for x in 0..n {
            let xf = x as f32;
            let yf = y as f32;
            let d = ((xf - nf / 2.0).powi(2) + (yf - nf / 2.0).powi(2)).sqrt();
            let px: [u8; 4] = if d < nf * 0.46 {
                let in_v = xf > nf * 0.30
                    && xf < nf * 0.70
                    && yf > nf * 0.30
                    && yf < nf * 0.70
                    && (xf - nf * 0.30) < (yf - nf * 0.30) * 0.5 + nf * 0.20
                    && (xf - nf * 0.30) > (yf - nf * 0.30) * 0.5 - nf * 0.20;
                if in_v {
                    [255, 255, 255, 255]
                } else {
                    [0x1F, 0x4E, 0x8C, 255]
                }
            } else {
                [0, 0, 0, 0]
            };
            rgba.extend_from_slice(&px);
        }
    }
    Icon::from_rgba(rgba, n as u32, n as u32).ok()
}

/// Launches the native OS desktop window with an embedded OS WebView (WebView2 on Windows,
/// WebKitGTK on Linux, WKWebView on macOS) wired directly to `router` via custom protocol
/// `voad://localhost/` — zero TCP ports opened.
pub fn run_native_window(rt: tokio::runtime::Runtime, router: Router) -> Result<()> {
    let event_loop = EventLoop::new();
    let title = format!(
        "Voad v{} — Rust Oracle Database IDE ({})",
        env!("CARGO_PKG_VERSION"),
        crate::paths::runtime_mode_label()
    );

    let mut wb = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(960.0, 640.0));
    if let Some(icon) = build_app_icon() {
        wb = wb.with_window_icon(Some(icon));
    }
    let window = wb.build(&event_loop)?;

    let webview_data_dir = crate::paths::voad_data_dir().join("webview-data");
    let _ = std::fs::create_dir_all(&webview_data_dir);
    let mut web_context = WebContext::new(Some(webview_data_dir));

    let rt_handle = rt.handle().clone();
    let router_for_proto = router.clone();

    let builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_asynchronous_custom_protocol("voad".into(), move |_webview_id, request, responder| {
            let router_clone = router_for_proto.clone();
            rt_handle.spawn(async move {
                let response = dispatch_in_process(router_clone, request).await;
                responder.respond(response);
            });
        })
        .with_url("voad://localhost/")
        .with_devtools(cfg!(debug_assertions));

    #[cfg(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    ))]
    let _webview = builder.build(&window)?;

    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    )))]
    let _webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .ok_or_else(|| anyhow::anyhow!("GTK default_vbox unavailable"))?;
        builder.build_gtk(vbox)?
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
