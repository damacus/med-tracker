use super::RenderError;
use crate::models::care::measurements::trends::ReportWeek;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, codecs::png::PngEncoder};
use sea_orm::prelude::Decimal;
use serde::Serialize;
use serde_json::Value;

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 420;
const PADDING: u32 = 18;
const PRINT_WIDTH_HUNDREDTHS_MM: u32 = 16_300;
const PRINT_HEIGHT_HUNDREDTHS_MM: u32 = 5_705;
const INK: Rgb<u8> = Rgb([23, 74, 70]);
const GRID: Rgb<u8> = Rgb([218, 228, 224]);
const PAPER: Rgb<u8> = Rgb([255, 255, 255]);

type Pixel = (u32, u32);

#[derive(Serialize)]
pub(super) struct Chart {
    png: String,
    y_ticks: Vec<Tick>,
    x_ticks: Vec<Tick>,
}

#[derive(Serialize)]
struct Tick {
    offset_mm: String,
    label: String,
}

fn print_offset(pixel: u32, pixels: u32, hundredths_mm: u32) -> String {
    let units = (pixel * hundredths_mm + pixels / 2) / pixels;
    Decimal::new(i64::from(units), 2).to_string()
}

fn x_at(index: usize, count: usize) -> u32 {
    if count == 1 {
        return WIDTH / 2;
    }
    let span = (WIDTH - 2 * PADDING) as usize;
    PADDING + (span * index / (count - 1)) as u32
}

struct Plot {
    low: Decimal,
    high: Decimal,
    points: Vec<Option<Pixel>>,
}

impl Plot {
    fn for_values(values: &[Option<Decimal>]) -> Option<Self> {
        let masses = || values.iter().filter_map(|value| *value);
        let min = masses().min()?;
        let max = masses().max()?;
        let step = ((max - min) / Decimal::from(4)).ceil().max(Decimal::ONE);
        let low = ((min / step).floor() - Decimal::ONE).max(Decimal::ZERO) * step;
        let high = ((max / step).ceil() + Decimal::ONE) * step;
        let mut plot = Self {
            low,
            high,
            points: Vec::new(),
        };
        plot.points = values
            .iter()
            .enumerate()
            .map(|(index, value)| value.map(|value| (x_at(index, values.len()), plot.y(value))))
            .collect();
        Some(plot)
    }

    fn y(&self, value: Decimal) -> u32 {
        let span = Decimal::from(HEIGHT - 2 * PADDING);
        let offset = ((self.high - value) * span / (self.high - self.low)).round();
        PADDING + u32::try_from(offset).expect("weight plot offset fits the image")
    }

    fn y_values(&self) -> [Decimal; 3] {
        [
            self.high,
            (self.high + self.low) / Decimal::from(2),
            self.low,
        ]
    }

    fn image(&self) -> RgbImage {
        let mut image = RgbImage::from_pixel(WIDTH, HEIGHT, PAPER);
        for value in self.y_values() {
            let y = self.y(value);
            for x in PADDING..=WIDTH - PADDING {
                image.put_pixel(x, y, GRID);
            }
        }
        for pair in self.points.windows(2) {
            if let [Some(start), Some(end)] = pair {
                stroke(&mut image, *start, *end);
            }
        }
        for &point in self.points.iter().flatten() {
            dot(&mut image, point, 8);
        }
        image
    }
}

fn dot(image: &mut RgbImage, point: Pixel, radius: i32) {
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= radius * radius {
                image.put_pixel(
                    point.0.saturating_add_signed(dx),
                    point.1.saturating_add_signed(dy),
                    INK,
                );
            }
        }
    }
}

fn stroke(image: &mut RgbImage, start: Pixel, end: Pixel) {
    let x = start.0 as i32;
    let y = start.1 as i32;
    let dx = end.0 as i32 - x;
    let dy = end.1 as i32 - y;
    let steps = dx.abs().max(dy.abs()).max(1);
    for step in 0..=steps {
        let point = (
            (x + dx * step / steps) as u32,
            (y + dy * step / steps) as u32,
        );
        dot(image, point, 3);
    }
}

pub(super) fn chart(weeks: &[ReportWeek], labels: &Value) -> Result<Option<Chart>, RenderError> {
    let weights: Vec<_> = weeks
        .iter()
        .map(|week| {
            week.average_kg
                .as_deref()
                .map(str::parse::<Decimal>)
                .transpose()
        })
        .collect::<Result<_, _>>()
        .map_err(|_| RenderError::Template)?;
    let Some(plot) = Plot::for_values(&weights) else {
        return Ok(None);
    };
    let image = plot.image();
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(image.as_raw(), WIDTH, HEIGHT, ExtendedColorType::Rgb8)
        .map_err(|_| RenderError::Engine)?;
    let y_ticks = plot
        .y_values()
        .into_iter()
        .map(|value| Tick {
            offset_mm: print_offset(plot.y(value), HEIGHT, PRINT_HEIGHT_HUNDREDTHS_MM),
            label: value.normalize().to_string(),
        })
        .collect();
    let last = weeks.len() - 1;
    let mut indices = vec![0, last / 2, last];
    indices.dedup();
    let x_ticks = indices
        .into_iter()
        .map(|index| Tick {
            offset_mm: print_offset(x_at(index, weeks.len()), WIDTH, PRINT_WIDTH_HUNDREDTHS_MM),
            label: crate::views::local_date(weeks[index].end_date, labels),
        })
        .collect();
    Ok(Some(Chart {
        png: STANDARD.encode(bytes),
        x_ticks,
        y_ticks,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gp_weekly_weight_plot_keeps_missing_slots_and_draws_single_and_steady_values() {
        assert!(Plot::for_values(&[None, None]).is_none());
        let mass = Decimal::new(8031, 2);
        let single = Plot::for_values(&[Some(mass)]).unwrap();
        let (x, y) = single.points[0].unwrap();
        assert_eq!(x, WIDTH / 2);
        assert_eq!(*single.image().get_pixel(x, y), INK);
        let sparse = Plot::for_values(&[Some(mass), None, Some(mass)]).unwrap();
        let (_, steady_y) = sparse.points[0].unwrap();
        assert_eq!(steady_y, sparse.points[2].unwrap().1);
        assert_ne!(*sparse.image().get_pixel(x_at(1, 3), steady_y), INK);
        let steady = Plot::for_values(&[Some(mass), Some(mass)]).unwrap();
        let (_, steady_y) = steady.points[0].unwrap();
        assert_eq!(*steady.image().get_pixel(WIDTH / 2, steady_y), INK);
    }
}
