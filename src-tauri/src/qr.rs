//! 从图片中识别二维码（rqrr 纯 Rust 解码）。

use image::DynamicImage;

fn try_decode(img: &DynamicImage) -> Option<String> {
    let gray = img.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(gray);
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let content = content.trim().to_string();
            if !content.is_empty() {
                return Some(content);
            }
        }
    }
    None
}

pub fn decode_dynamic(img: DynamicImage) -> Result<String, String> {
    if let Some(s) = try_decode(&img) {
        return Ok(s);
    }
    // 整屏截图里的二维码可能比较小，尝试放大/缩小几个尺寸再识别一次
    let base = img.to_rgb8();
    let (w, h) = (base.width(), base.height());
    let max_side = w.max(h);
    for target in [1600u32, 2400u32, 800u32] {
        if max_side == 0 || max_side == target {
            continue;
        }
        let scale = target as f64 / max_side as f64;
        let nw = ((w as f64 * scale).round() as u32).max(1);
        let nh = ((h as f64 * scale).round() as u32).max(1);
        if nw > 6000 || nh > 6000 {
            continue;
        }
        let resized = image::imageops::resize(
            &base,
            nw,
            nh,
            image::imageops::FilterType::Lanczos3,
        );
        if let Some(s) = try_decode(&DynamicImage::ImageRgb8(resized)) {
            return Ok(s);
        }
    }
    Err("未能从图片中识别出二维码（请确认图片清晰、二维码完整）".into())
}

pub fn decode_bytes(bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|_| "无法读取图片文件".to_string())?;
    decode_dynamic(img)
}

pub fn decode_rgba(width: usize, height: usize, rgba: Vec<u8>) -> Result<String, String> {
    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba)
        .ok_or_else(|| "剪贴板图片数据异常".to_string())?;
    decode_dynamic(DynamicImage::ImageRgba8(img))
}
