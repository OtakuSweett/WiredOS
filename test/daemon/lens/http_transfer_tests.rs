use super::{
    build_lens_handoff_html, encode_lens_jpeg, extract_between, lens_result_notification,
    start_lens_handoff_server, validate_lens_image,
};
use base64::Engine;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[test]
pub fn link_preview_extraction_keeps_unicode_offsets_and_ignores_ascii_case() {
    let html = "İ banner 🙂 <META PROPERTY=\"og:title\" CONTENT=\"Café 東京\">";
    assert_eq!(
        extract_between(html, "property=\"og:title\" content=\"", "\""),
        Some("Café 東京".to_owned())
    );
    assert_eq!(
        extract_between("<TITLE>Résumé</TITLE>", "<title>", "</title>"),
        Some("Résumé".to_owned())
    );
}

#[test]
pub fn lens_handoff_html_embeds_valid_base64_and_multipart_form() {
    let payload = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    let html = build_lens_handoff_html(&payload, "capture.jpg", "image/jpeg", 123456, 1920, 1080);

    assert!(html.contains("method=\"POST\""));
    assert!(html.contains("enctype=\"multipart/form-data\""));
    assert!(html.contains("https://www.google.com/searchbyimage/upload"));
    assert!(html.contains("name=\"encoded_image\""));
    assert!(html.contains("new DataTransfer()"));
    assert!(html.contains("<button type=\"submit\">"));

    let b64 = base64::engine::general_purpose::STANDARD.encode(payload);
    assert!(html.contains(&format!("atob(\"{b64}\")")));
}

#[test]
pub fn lens_handoff_server_rejects_invalid_token_and_closes_after_one_shot() {
    let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        8,
        8,
        image::Rgba([20, 80, 160, 0]),
    ));
    assert!(validate_lens_image(&img).is_err());
    assert!(validate_lens_image(&image::DynamicImage::new_rgba8(0, 0)).is_err());
    let opaque_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        8,
        8,
        image::Rgba([20, 80, 160, 255]),
    ));
    assert!(validate_lens_image(&opaque_img).is_ok());

    let jpeg = encode_lens_jpeg(&img).expect("in-memory JPEG encode");
    assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
    let decoded = image::load_from_memory(&jpeg).expect("decode encoded lens JPEG");
    assert_eq!(decoded.color(), image::ColorType::Rgb8);

    let (url, handle) =
        start_lens_handoff_server(&jpeg, "capture.jpg", "image/jpeg", Duration::from_secs(5))
            .expect("start handoff server");
    let stripped = url.strip_prefix("http://").expect("http url");
    let (addr, path) = stripped.split_once('/').expect("addr and path");
    let token_path = format!("/{path}");

    // Wrong token must receive 404 without killing the listener.
    let mut bad = TcpStream::connect(addr).expect("connect for bad token");
    bad.write_all(b"GET /wrong-token HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .expect("write bad request");
    let mut bad_resp = String::new();
    bad.read_to_string(&mut bad_resp).expect("read 404");
    assert!(bad_resp.starts_with("HTTP/1.1 404 Not Found"));

    // Valid token must receive 200 OK with the HTML handoff and close the server.
    let mut good = TcpStream::connect(addr).expect("connect for valid token");
    good.write_all(format!("GET {token_path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes())
        .expect("write valid request");
    let mut good_resp = String::new();
    good.read_to_string(&mut good_resp).expect("read 200");
    assert!(good_resp.starts_with("HTTP/1.1 200 OK"));
    assert!(good_resp.contains("Cache-Control: no-store"));
    assert!(good_resp.contains("https://www.google.com/searchbyimage/upload"));

    handle
        .join()
        .expect("handoff thread must exit after one-shot");
    assert!(TcpStream::connect(addr).is_err());

    // Timeout closes idle listener cleanly.
    let (t_url, t_handle) = start_lens_handoff_server(
        &jpeg,
        "capture.jpg",
        "image/jpeg",
        Duration::from_millis(80),
    )
    .expect("start timeout server");
    t_handle.join().expect("timeout thread must exit");
    let t_addr = t_url
        .strip_prefix("http://")
        .and_then(|s| s.split('/').next())
        .expect("timeout addr");
    assert!(TcpStream::connect(t_addr).is_err());

    let (title, body) = lens_result_notification(&Err(std::io::Error::other("timeout")));
    assert_eq!(title, "Upload failed");
    assert!(body.contains("timeout"));
}
