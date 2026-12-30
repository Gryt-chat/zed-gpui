// Changed by Gryt-chat in 2026: `RenderImage::mip`, halved copies for drawing small, in premultiplied alpha, and `halved_when_drawn`.
use crate::{DevicePixels, Pixels, Result, SharedString, Size, size};
use smallvec::SmallVec;

use image::{Delay, Frame};
use std::{
    borrow::Cow,
    fmt,
    hash::Hash,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

/// A source of assets for this app to use.
pub trait AssetSource: 'static + Send + Sync {
    /// Load the given asset from the source path.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;

    /// List the assets at the given path.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

impl AssetSource for () {
    fn load(&self, _path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

// Added by Gryt-chat: two threads that make the halved copies.
mod halving {
    use std::sync::{Arc, OnceLock, mpsc};

    type Job = Box<dyn FnOnce() + Send>;

    pub fn run(job: Job) {
        static JOBS: OnceLock<parking_lot::Mutex<mpsc::Sender<Job>>> = OnceLock::new();
        let jobs = JOBS.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            let rx = Arc::new(parking_lot::Mutex::new(rx));
            for i in 0..2 {
                let rx = rx.clone();
                let _ = std::thread::Builder::new().name(format!("mip-{i}")).spawn(move || {
                    loop {
                        let Ok(job) = rx.lock().recv() else { break };
                        job();
                    }
                });
            }
            parking_lot::Mutex::new(tx)
        });
        if let Err(mpsc::SendError(job)) = jobs.lock().send(job) {
            job();
        }
    }
}

/// A unique identifier for the image cache
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ImageId(pub usize);

#[derive(PartialEq, Eq, Hash, Clone)]
#[expect(missing_docs)]
pub struct RenderImageParams {
    pub image_id: ImageId,
    pub frame_index: usize,
}

/// A cached and processed image, in BGRA format
pub struct RenderImage {
    /// The ID associated with this image
    pub id: ImageId,
    /// The scale factor of this image on render.
    pub(crate) scale_factor: f32,
    data: SmallVec<[Frame; 1]>,
    mips: parking_lot::Mutex<Vec<(usize, u32, Arc<RenderImage>)>>,
    asked: parking_lot::Mutex<Vec<(usize, u32)>>,
    halve_now: bool,
}

impl PartialEq for RenderImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RenderImage {}

impl RenderImage {
    /// Create a new image from the given data.
    pub fn new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

        Self {
            id: ImageId(NEXT_ID.fetch_add(1, SeqCst)),
            scale_factor: 1.0,
            data: data.into(),
            mips: Default::default(),
            asked: Default::default(),
            halve_now: false,
        }
    }

    // Added by Gryt-chat: a video frame is replaced before a worker could halve it, so it never showed.
    /// Make the halved copy on the frame that first draws this image small, rather than on a worker.
    pub fn halved_when_drawn(mut self) -> Self {
        self.halve_now = true;
        self
    }

    pub(crate) fn halves_when_drawn(&self) -> bool {
        self.halve_now
    }

    /// The frame halved `level` times with a tent filter, for drawing well below full size
    /// without the aliasing of sampling a large texture once per pixel.
    pub fn mip(&self, frame_index: usize, level: u32) -> Option<Arc<RenderImage>> {
        let below = {
            let mips = self.mips.lock();
            if let Some((_, _, m)) = mips.iter().find(|(f, l, _)| *f == frame_index && *l == level) {
                return Some(m.clone());
            }
            match level {
                0 | 1 => None,
                _ => mips.iter().find(|(f, l, _)| *f == frame_index && *l == level - 1).map(|(_, _, m)| m.clone()),
            }
        };
        let source = match &below {
            Some(m) => m.data.first()?.buffer(),
            None => self.data.get(frame_index)?.buffer(),
        };
        let halvings = if below.is_some() { 1 } else { level };
        let mut out = source.clone();
        // Straight alpha: halving it as is mixes the black under transparent pixels into the edge.
        for p in out.pixels_mut() {
            let a = p[3] as u32;
            for c in 0..3 {
                p[c] = ((p[c] as u32 * a + 127) / 255) as u8;
            }
        }
        for _ in 0..halvings {
            let (w, h) = out.dimensions();
            out = image::imageops::resize(&out, (w / 2).max(1), (h / 2).max(1), image::imageops::FilterType::Triangle);
        }
        for p in out.pixels_mut() {
            let a = p[3] as u32;
            if a > 0 {
                for c in 0..3 {
                    p[c] = ((p[c] as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        let mut m = RenderImage::new([Frame::new(out)]);
        m.scale_factor = self.scale_factor;
        let m = Arc::new(m);
        let mut mips = self.mips.lock();
        if let Some((_, _, done)) = mips.iter().find(|(f, l, _)| *f == frame_index && *l == level) {
            return Some(done.clone());
        }
        mips.push((frame_index, level, m.clone()));
        Some(m)
    }

    // Added by Gryt-chat: halving a large picture takes tens of milliseconds, so it's done on
    // a worker. `None` until the copy is ready.
    #[doc(hidden)]
    pub fn mip_ready(self: &Arc<Self>, frame_index: usize, level: u32) -> Option<Arc<RenderImage>> {
        if let Some((_, _, m)) = self.mips.lock().iter().find(|(f, l, _)| *f == frame_index && *l == level) {
            return Some(m.clone());
        }
        let mut asked = self.asked.lock();
        if !asked.contains(&(frame_index, level)) {
            asked.push((frame_index, level));
            let image = self.clone();
            halving::run(Box::new(move || {
                image.mip(frame_index, level);
            }));
        }
        None
    }

    pub(crate) fn mips(&self) -> Vec<Arc<RenderImage>> {
        self.mips.lock().iter().map(|(_, _, m)| m.clone()).collect()
    }

    /// Convert this image into a byte slice.
    pub fn as_bytes(&self, frame_index: usize) -> Option<&[u8]> {
        self.data
            .get(frame_index)
            .map(|frame| frame.buffer().as_raw().as_slice())
    }

    /// Get the size of this image, in pixels.
    pub fn size(&self, frame_index: usize) -> Size<DevicePixels> {
        self.data
            .get(frame_index)
            .map(|frame| {
                let (width, height) = frame.buffer().dimensions();
                size(width.into(), height.into())
            })
            .unwrap_or_default()
    }

    /// Get the size of this image, in pixels for display, adjusted for the scale factor.
    pub(crate) fn render_size(&self, frame_index: usize) -> Size<Pixels> {
        self.size(frame_index)
            .map(|v| (v.0 as f32 / self.scale_factor).into())
    }

    /// Get the delay of this frame from the previous
    pub fn delay(&self, frame_index: usize) -> Delay {
        self.data
            .get(frame_index)
            .map(|frame| frame.delay())
            .unwrap_or(Delay::from_numer_denom_ms(100, 1))
    }

    /// Get the number of frames for this image.
    pub fn frame_count(&self) -> usize {
        self.data.len()
    }
}

impl fmt::Debug for RenderImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageData")
            .field("id", &self.id)
            .field("size", &self.data.first().map(|f| f.buffer().dimensions()))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smallvec::SmallVec;

    #[test]
    fn empty_render_image_does_not_panic() {
        let image = RenderImage::new(SmallVec::new());
        assert_eq!(image.frame_count(), 0);
        assert_eq!(image.size(0), Size::default());
        assert_eq!(image.as_bytes(0), None);
        assert_eq!(image.render_size(0), Size::default());
        assert_eq!(image.delay(0), Delay::from_numer_denom_ms(100, 1));
        let _ = format!("{image:?}");
    }

    #[test]
    fn a_halved_copy_is_made_on_a_worker() {
        let image = Arc::new(RenderImage::new([Frame::new(image::RgbaImage::new(64, 64))]));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mip = loop {
            if let Some(mip) = image.mip_ready(0, 3) {
                break mip;
            }
            assert!(std::time::Instant::now() < deadline, "the copy never came back");
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!(mip.size(0), size(DevicePixels(8), DevicePixels(8)));
        assert!(Arc::ptr_eq(&mip, &image.mip_ready(0, 3).expect("kept")));
    }

    #[test]
    fn halved_copies_take_no_colour_from_transparent_pixels() {
        let mut picture = image::RgbaImage::new(8, 8);
        for (x, _, p) in picture.enumerate_pixels_mut() {
            *p = if x < 4 {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([255, 255, 255, 255])
            };
        }
        let image = RenderImage::new([Frame::new(picture)]);
        let mip = image.mip(0, 2).expect("mip");
        let pixels = mip.as_bytes(0).expect("pixels");
        assert_eq!(mip.size(0), size(DevicePixels(2), DevicePixels(2)));
        assert!(
            pixels.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255),
            "the edge stays soft"
        );
        for p in pixels.chunks_exact(4).filter(|p| p[3] > 0) {
            assert_eq!(&p[..3], &[255, 255, 255], "white came out darker: {p:?}");
        }
    }
}
