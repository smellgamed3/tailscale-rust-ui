//! Programmatic Tailscale-inspired 3x3 dot-matrix RGBA icons for the system tray.

use tauri::image::Image;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconState {
    Connected,
    ExitNodeActive,
    Starting,
    Stopped,
    NeedsLogin,
    Offline,
}

fn color_for_state(state: IconState) -> ([u8; 4], [u8; 4], [u8; 4]) {
    match state {
        IconState::Connected => (
            [255, 255, 255, 255],
            [147, 197, 253, 165],
            [37, 99, 235, 255],
        ),
        IconState::ExitNodeActive => (
            [255, 255, 255, 255],
            [167, 243, 208, 175],
            [16, 150, 110, 255],
        ),
        IconState::Starting => (
            [255, 255, 255, 255],
            [253, 230, 138, 170],
            [217, 119, 6, 255],
        ),
        IconState::NeedsLogin => (
            [255, 255, 255, 255],
            [254, 202, 202, 165],
            [220, 38, 38, 255],
        ),
        IconState::Stopped => (
            [226, 232, 240, 240],
            [100, 116, 139, 150],
            [51, 65, 85, 255],
        ),
        IconState::Offline => (
            [148, 163, 184, 200],
            [71, 85, 105, 120],
            [30, 41, 59, 255],
        ),
    }
}

pub fn render_rgba(state: IconState, size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let (active_col, dim_col, bg_col) = color_for_state(state);

    let s = size as f32;
    let half = s * 0.5;
    let corner_r = s * 0.24;
    let pad = s * 0.04;
    let box_half = half - pad - corner_r;

    let active_mask = [
        false, false, false,
        true,  true,  true,
        false, true,  false,
    ];
    let spacing = s * 0.24;
    let dot_r = s * 0.095;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            let dx = (px - half).abs() - box_half;
            let dy = (py - half).abs() - box_half;
            let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
            let inside = dx.max(dy).min(0.0);
            let sdf = outside + inside - corner_r;

            let bg_alpha = (0.5 - sdf).clamp(0.0, 1.0);
            if bg_alpha <= 0.0 {
                continue;
            }

            let mut col = [
                bg_col[0] as f32,
                bg_col[1] as f32,
                bg_col[2] as f32,
                bg_col[3] as f32 * bg_alpha,
            ];

            for row in 0..3 {
                for col_i in 0..3 {
                    let cx = half + (col_i as f32 - 1.0) * spacing;
                    let cy = half + (row as f32 - 1.0) * spacing;
                    let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                    let dot_a = (dot_r + 0.6 - dist).clamp(0.0, 1.0);
                    if dot_a > 0.0 {
                        let is_active = active_mask[row * 3 + col_i];
                        let dc = if is_active { active_col } else { dim_col };
                        let a = dot_a * (dc[3] as f32 / 255.0);
                        col[0] = dc[0] as f32 * a + col[0] * (1.0 - a);
                        col[1] = dc[1] as f32 * a + col[1] * (1.0 - a);
                        col[2] = dc[2] as f32 * a + col[2] * (1.0 - a);
                    }
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            pixels[idx] = col[0].round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = col[1].round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = col[2].round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = col[3].round().clamp(0.0, 255.0) as u8;
        }
    }

    pixels
}

pub fn make_tray_image(state: IconState) -> Image<'static> {
    let size = 32u32;
    let rgba = render_rgba(state, size);
    Image::new_owned(rgba, size, size)
}
