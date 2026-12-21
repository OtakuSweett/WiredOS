use super::extract;
use image::{DynamicImage, GrayImage, Luma};

#[test]
fn processes_a_blank_image_without_temporary_files() {
    let image = DynamicImage::ImageLuma8(GrayImage::from_pixel(64, 32, Luma([255])));
    assert!(extract(&image, "eng+spa").is_empty());
}
