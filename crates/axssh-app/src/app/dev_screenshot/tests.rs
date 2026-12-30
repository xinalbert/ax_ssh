use std::future::pending;

use super::*;

#[tokio::test]
async fn screenshot_endpoint_returns_png_for_the_requested_window() {
    let (mut client, server) = UnixStream::pair().unwrap();
    let ctx = egui::Context::default();
    let (sender, mut requests) = mpsc::channel(1);
    let responder = tokio::spawn(async move { respond(server, &ctx, &sender).await });
    client
        .write_all(b"GET /screenshot.png?window=2 HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .await
        .unwrap();
    let request = timeout(IO_TIMEOUT, requests.recv()).await.unwrap().unwrap();
    assert_eq!(request.window, 2);
    let pixels = ColorImage::filled([3, 2], egui::Color32::GREEN);
    request.reply.send(Ok(Arc::new(pixels))).unwrap();

    let mut response = Vec::new();
    client.read_to_end(&mut response).await.unwrap();
    responder.await.unwrap();
    let end = response
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .unwrap();
    let headers = std::str::from_utf8(&response[..end]).unwrap();
    assert!(headers.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(headers.contains("\r\nContent-Type: image/png\r\n"));
    assert!(headers.contains("\r\nCache-Control: no-store\r\n"));
    let png = &response[end + 4..];
    assert!(headers.contains(&format!("Content-Length: {}", png.len())));
    let decoded = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .unwrap()
        .into_rgba8();
    assert_eq!(decoded.dimensions(), (3, 2));
    assert!(decoded.pixels().all(|pixel| pixel.0 == [0, 255, 0, 255]));
}

#[tokio::test]
async fn screenshot_endpoint_rejects_an_oversized_request_before_capturing() {
    let (mut client, server) = UnixStream::pair().unwrap();
    let ctx = egui::Context::default();
    let (sender, mut requests) = mpsc::channel(1);
    let responder = tokio::spawn(async move { respond(server, &ctx, &sender).await });
    client.write_all(&[b'x'; MAX_HEADER_BYTES]).await.unwrap();
    let mut response = Vec::new();
    client.read_to_end(&mut response).await.unwrap();
    responder.await.unwrap();
    assert!(response.starts_with(b"HTTP/1.1 400 Bad Request\r\n"));
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn screenshot_readback_uses_only_the_selected_viewport() {
    let ctx = egui::Context::default();
    let viewport = ViewportId::from_hash_of("detached");
    let (sender, requests) = mpsc::channel(1);
    let mut endpoint = Endpoint {
        worker: tokio::spawn(pending()),
        requests,
        in_flight: Weak::new(),
    };
    let (reply, image) = oneshot::channel();
    sender.try_send(Request { window: 1, reply }).unwrap();
    let mut input = egui::RawInput::default();
    input
        .viewports
        .insert(viewport, egui::ViewportInfo::default());
    ctx.set_embed_viewports(false);
    let mut output = ctx.run_ui(input, |ui| {
        ui.ctx()
            .show_viewport_deferred(viewport, egui::ViewportBuilder::default(), |_, _| {});
        endpoint.capture(ui.ctx(), [viewport].into_iter());
    });
    output.textures_delta.clear();
    let commands = &output.viewport_output[&viewport].commands;
    assert!(commands.contains(&ViewportCommand::RequestPaintWhileHidden));
    let callback = commands
        .iter()
        .find_map(|command| match command {
            ViewportCommand::Screenshot(callback) => Some(callback.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        !output.viewport_output[&ViewportId::ROOT]
            .commands
            .iter()
            .any(|command| matches!(command, ViewportCommand::Screenshot(_)))
    );
    callback.complete(Arc::new(ColorImage::filled([1, 1], egui::Color32::WHITE)));
    assert_eq!(image.await.unwrap().unwrap().resolution(), [1, 1]);
    assert_eq!(endpoint.in_flight.strong_count(), 0);
}
