use super::*;
use image::{ExtendedColorType, GenericImageView};

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let pixels = vec![120; usize::try_from(width * height).unwrap()];
    let mut bytes = Vec::new();
    JpegEncoder::new(&mut bytes)
        .encode(&pixels, width, height, ExtendedColorType::L8)
        .unwrap();
    bytes
}

#[tokio::test]
async fn reading_photo_decoder_sanitises_and_limits_the_crop() {
    let mut upload = jpeg(24, 12);
    let marker = b"\xff\xfe\x00\x11private comment";
    upload.splice(2..2, marker.iter().copied());
    let photo = decode(&STANDARD.encode(&upload)).await.unwrap();
    assert_eq!(photo.digest, <[u8; 32]>::from(Sha256::digest(&upload)));
    assert!(
        !photo
            .jpeg
            .windows(marker.len())
            .any(|window| window == marker)
    );
    assert_eq!(
        image::load_from_memory_with_format(&photo.jpeg, ImageFormat::Jpeg)
            .unwrap()
            .dimensions(),
        (24, 12)
    );

    for invalid in [
        String::new(),
        format!("data:image/jpeg;base64,{}", STANDARD.encode(&upload)),
        STANDARD.encode(&upload[..4]),
        STANDARD.encode(jpeg(2049, 1)),
        STANDARD.encode(jpeg(1, 2049)),
        STANDARD.encode(vec![0; 1024 * 1024 + 1]),
    ] {
        assert!(matches!(
            decode(&invalid).await,
            Err(OperationError::Validation { .. })
        ));
    }
}
