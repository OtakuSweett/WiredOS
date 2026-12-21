use super::{decode, extract_openable_url};
use image::{DynamicImage, GrayImage, Luma};
use qrcode::{Color, QrCode};

#[test]
fn decodes_qr_from_an_in_memory_image() {
    let code = QrCode::new(b"wiredos://migration-check").unwrap();
    let width = code.width();
    let scale = 8usize;
    let quiet_zone = 4usize;
    let side = (width + quiet_zone * 2) * scale;
    let mut pixels = GrayImage::from_pixel(side as u32, side as u32, Luma([255]));

    for (index, color) in code.to_colors().iter().enumerate() {
        if *color == Color::Dark {
            let x = (index % width + quiet_zone) * scale;
            let y = (index / width + quiet_zone) * scale;
            for dy in 0..scale {
                for dx in 0..scale {
                    pixels.put_pixel((x + dx) as u32, (y + dy) as u32, Luma([0]));
                }
            }
        }
    }

    assert_eq!(
        decode(&DynamicImage::ImageLuma8(pixels)),
        "wiredos://migration-check"
    );
}

#[test]
fn returns_empty_for_an_image_without_codes() {
    let image = DynamicImage::ImageLuma8(GrayImage::from_pixel(32, 32, Luma([255])));
    assert!(decode(&image).is_empty());
}

#[test]
fn extract_openable_url_accepts_valid_http_and_https() {
    assert_eq!(
        extract_openable_url("https://example.com/path?a=1#top"),
        Some("https://example.com/path?a=1#top")
    );
    assert_eq!(
        extract_openable_url("  http://example.com  "),
        Some("http://example.com")
    );
    assert_eq!(
        extract_openable_url("HTTPS://EXAMPLE.ORG/test"),
        Some("HTTPS://EXAMPLE.ORG/test")
    );
}

#[test]
fn extract_openable_url_rejects_unsafe_or_non_url_payloads() {
    for payload in [
        "",
        "   ",
        "plain text",
        "0123456789012",
        "WIFI:T:WPA;S:MyNet;P:secret;;",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "data:text/html,<script>alert(1)</script>",
        "ssh://user@host",
        "mailto:test@example.com",
        "https://",
        "http:///path",
        "https://example.com/a b",
        "https://example.com\nhttps://evil.com",
        "https://example.com\x07",
        "-https://example.com",
    ] {
        assert_eq!(
            extract_openable_url(payload),
            None,
            "expected None for {payload:?}"
        );
    }
}
