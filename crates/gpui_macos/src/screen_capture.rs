// Changed by Gryt-chat in 2026: shareable() and capture(), a display or window capture at a chosen size, rate and pixel format.
use anyhow::{Result, anyhow};
use block2::RcBlock;
use collections::HashMap;
use futures::channel::oneshot;
use gpui::{
    DevicePixels, ForegroundExecutor, ScreenCaptureFrame, ScreenCaptureSource, ScreenCaptureStream,
    SharedString, SourceMetadata, size,
};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
};
use objc2_app_kit::NSScreen;
use objc2_core_graphics::{CGDirectDisplayID, CGDisplayCopyDisplayMode, CGDisplayMode};
use objc2_core_media::CMSampleBuffer;
use objc2_foundation::{NSArray, NSError, NSNumber, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamOutput, SCStreamOutputType, SCWindow,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub struct MacScreenCaptureSource {
    sc_display: Retained<SCDisplay>,
    meta: Option<ScreenMeta>,
}

pub struct MacScreenCaptureStream {
    sc_stream: Retained<SCStream>,
    sc_stream_output: Retained<StreamOutput>,
    meta: SourceMetadata,
}

impl MacScreenCaptureSource {
    fn metadata(&self) -> SourceMetadata {
        let display_id = unsafe { self.sc_display.displayID() };
        let display_mode = CGDisplayCopyDisplayMode(display_id);
        let width = CGDisplayMode::pixel_width(display_mode.as_deref());
        let height = CGDisplayMode::pixel_height(display_mode.as_deref());
        let size = size(DevicePixels(width as i32), DevicePixels(height as i32));
        let (label, is_main) = self
            .meta
            .clone()
            .map(|meta| (meta.label, meta.is_main))
            .unzip();

        SourceMetadata {
            id: display_id as u64,
            label,
            is_main,
            resolution: size,
        }
    }
}

impl ScreenCaptureSource for MacScreenCaptureSource {
    fn metadata(&self) -> Result<SourceMetadata> {
        Ok(self.metadata())
    }

    fn stream(
        &self,
        _foreground_executor: &ForegroundExecutor,
        frame_callback: Box<dyn Fn(ScreenCaptureFrame) + Send>,
    ) -> oneshot::Receiver<Result<Box<dyn ScreenCaptureStream>>> {
        let (sender, receiver) = oneshot::channel();
        let metadata = self.metadata();

        unsafe {
            let excluded_windows = NSArray::<SCWindow>::new();
            let filter = SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &self.sc_display,
                &excluded_windows,
            );
            let configuration = SCStreamConfiguration::new();
            configuration.setScalesToFit(true);
            configuration.setPixelFormat(0x42475241);
            configuration.setWidth(metadata.resolution.width.0 as usize);
            configuration.setHeight(metadata.resolution.height.0 as usize);

            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &configuration,
                None,
            );
            let output = StreamOutput::new(frame_callback);
            let output_protocol = ProtocolObject::from_ref(&*output);

            if let Err(error) = stream.addStreamOutput_type_sampleHandlerQueue_error(
                output_protocol,
                SCStreamOutputType::Screen,
                None,
            ) {
                _ = sender.send(Err(anyhow!(
                    "failed to add stream output: {}",
                    error.localizedDescription()
                )));

                return receiver;
            }

            let state = Rc::new(RefCell::new(Some((sender, stream.clone(), output))));
            let handler = RcBlock::new(move |error: *mut NSError| {
                let Some((sender, stream, output)) = state.borrow_mut().take() else {
                    return;
                };
                let result = if let Some(error) = error.as_ref() {
                    Err(anyhow!(
                        "failed to start screen capture stream: {}",
                        error.localizedDescription()
                    ))
                } else {
                    Ok(Box::new(MacScreenCaptureStream {
                        meta: metadata.clone(),
                        sc_stream: stream,
                        sc_stream_output: output,
                    }) as Box<dyn ScreenCaptureStream>)
                };

                _ = sender.send(result);
            });
            stream.startCaptureWithCompletionHandler(Some(&handler));
        }

        receiver
    }
}

impl ScreenCaptureStream for MacScreenCaptureStream {
    fn metadata(&self) -> Result<SourceMetadata> {
        Ok(self.meta.clone())
    }
}

impl Drop for MacScreenCaptureStream {
    fn drop(&mut self) {
        unsafe {
            let output = ProtocolObject::from_ref(&*self.sc_stream_output);
            if let Err(error) = self
                .sc_stream
                .removeStreamOutput_type_error(output, SCStreamOutputType::Screen)
            {
                log::error!(
                    "failed to remove screen capture stream output: {}",
                    error.localizedDescription()
                );
            }

            let handler = RcBlock::new(move |error: *mut NSError| {
                if let Some(error) = error.as_ref() {
                    log::error!(
                        "failed to stop screen capture stream: {}",
                        error.localizedDescription()
                    );
                }
            });
            self.sc_stream
                .stopCaptureWithCompletionHandler(Some(&handler));
        }
    }
}

#[derive(Clone)]
struct ScreenMeta {
    label: SharedString,
    // Is this the screen with menu bar?
    is_main: bool,
}

fn screen_id_to_human_label(marker: MainThreadMarker) -> HashMap<CGDirectDisplayID, ScreenMeta> {
    let screens = NSScreen::screens(marker);
    let mut map = HashMap::default();

    let screen_number_key = NSString::from_str("NSScreenNumber");

    for (i, screen) in screens.iter().enumerate() {
        let description = screen.deviceDescription();
        let Some(obj) = description.objectForKey(&screen_number_key) else {
            continue;
        };
        let Some(screen_id) = obj.downcast_ref::<NSNumber>() else {
            continue;
        };
        let name = screen.localizedName().to_string();

        map.insert(
            screen_id.as_u32(),
            ScreenMeta {
                label: name.into(),
                is_main: i == 0,
            },
        );
    }

    map
}

pub(crate) fn get_sources(
    marker: MainThreadMarker,
) -> oneshot::Receiver<Result<Vec<Rc<dyn ScreenCaptureSource>>>> {
    let (tx, rx) = oneshot::channel();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let screen_id_to_label = screen_id_to_human_label(marker);

    let handler = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            let Some(tx) = tx.borrow_mut().take() else {
                return;
            };

            let result = if let Some(error) = unsafe { error.as_ref() } {
                Err(anyhow!(
                    "Screen share failed: {}",
                    error.localizedDescription()
                ))
            } else if let Some(content) = unsafe { content.as_ref() } {
                // SAFETY: Marked unsafe conservatively by objc2
                let result = unsafe { content.displays() }
                    .into_iter()
                    .map(|display| {
                        // SAFETY: Marked unsafe conservatively by objc2
                        let id = unsafe { display.displayID() };
                        let metadata = screen_id_to_label.get(&id).cloned();
                        let source = MacScreenCaptureSource {
                            sc_display: display,
                            meta: metadata,
                        };
                        Rc::new(source) as Rc<dyn ScreenCaptureSource>
                    })
                    .collect::<Vec<_>>();

                Ok(result)
            } else {
                // The two pointers are mutually exclusive, this should never happen
                Err(anyhow!("Screen share failed"))
            };

            _ = tx.send(result);
        },
    );

    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, true, &handler);
    }

    rx
}

struct StreamOutputIvars {
    frame_callback: Box<dyn Fn(ScreenCaptureFrame) + Send>,
}

define_class!(
    // SAFETY: `NSObject` has no subclassing requirements, and `StreamOutput` does not
    // implement `Drop`; `define_class!` manages destruction of its ivars.
    #[unsafe(super(NSObject))]
    #[ivars = StreamOutputIvars]
    struct StreamOutput;

    unsafe impl NSObjectProtocol for StreamOutput {}

    unsafe impl SCStreamOutput for StreamOutput {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn stream_did_output_sample_buffer_of_type(
            &self,
            _stream: &SCStream,
            sample_buffer: &CMSampleBuffer,
            buffer_type: SCStreamOutputType,
        ) {
            if buffer_type != SCStreamOutputType::Screen {
                return;
            }

            let Some(image_buffer) = (unsafe { sample_buffer.image_buffer() }) else {
                return;
            };
            (self.ivars().frame_callback)(ScreenCaptureFrame(image_buffer));
        }
    }
);

impl StreamOutput {
    fn new(frame_callback: Box<dyn Fn(ScreenCaptureFrame) + Send>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(StreamOutputIvars { frame_callback });
        unsafe { msg_send![super(this), init] }
    }
}

/// What `capture_display` asks ScreenCaptureKit for, where GPUI's own `stream` takes the defaults.
#[derive(Clone, Copy, Debug)]
pub struct CaptureSettings {
    /// Output size in pixels; the display is scaled to fit.
    pub width: u32,
    pub height: u32,
    /// Frames a second at most.
    pub fps: u32,
    /// A `CVPixelBuffer` pixel format, such as `'420v'` for an encoder.
    pub pixel_format: u32,
    pub shows_cursor: bool,
}

/// A display (by `CGDirectDisplayID`) or a window (by `CGWindowID`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureTarget {
    Display(u32),
    Window(u32),
}

/// Something a share can show: every display, and each titled window on screen that isn't ours.
#[derive(Clone, Debug)]
pub struct Shareable {
    pub target: CaptureTarget,
    /// A window's title, or a display's name.
    pub title: String,
    /// The app that owns a window; empty for a display.
    pub app: String,
    /// In pixels for a display, in points for a window; for the shape.
    pub width: u32,
    pub height: u32,
}

/// What can be shared right now. Answers on ScreenCaptureKit's queue.
pub fn shareable() -> oneshot::Receiver<Result<Vec<Shareable>>> {
    let (tx, rx) = oneshot::channel();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let ours = std::process::id() as i32;
    let handler = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        let Some(tx) = tx.borrow_mut().take() else { return };
        // SAFETY: ScreenCaptureKit hands either content or an error; both are only read here.
        let result = unsafe {
            match (content.as_ref(), error.as_ref()) {
                (_, Some(error)) => Err(anyhow!("screen capture: {}", error.localizedDescription())),
                (None, None) => Err(anyhow!("screen capture: no content")),
                (Some(content), None) => {
                    let mut items = Vec::new();
                    for (index, display) in content.displays().into_iter().enumerate() {
                        let id = display.displayID();
                        let mode = CGDisplayCopyDisplayMode(id);
                        let (width, height) = (CGDisplayMode::pixel_width(mode.as_deref()), CGDisplayMode::pixel_height(mode.as_deref()));
                        items.push(Shareable { target: CaptureTarget::Display(id), title: format!("Screen {}", index + 1), app: String::new(), width: width as u32, height: height as u32 });
                    }
                    for window in content.windows() {
                        let app = window.owningApplication();
                        if window.windowLayer() != 0 || !window.isOnScreen() || app.as_ref().is_some_and(|a| a.processID() == ours) {
                            continue;
                        }
                        let title = window.title().map(|t| t.to_string()).unwrap_or_default();
                        let frame = window.frame();
                        if title.is_empty() || frame.size.width < 64.0 || frame.size.height < 64.0 {
                            continue;
                        }
                        let app = app.map(|a| a.applicationName().to_string()).unwrap_or_default();
                        items.push(Shareable { target: CaptureTarget::Window(window.windowID()), title, app, width: frame.size.width as u32, height: frame.size.height as u32 });
                    }
                    Ok(items)
                }
            }
        };
        _ = tx.send(result);
    });
    // SAFETY: as in get_sources.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, true, &handler);
    }
    rx
}

/// Captures `target` with `settings`, calling `frame` on ScreenCaptureKit's queue for each new
/// frame. Dropping the stream stops it.
pub fn capture(
    target: CaptureTarget,
    settings: CaptureSettings,
    frame: Box<dyn Fn(ScreenCaptureFrame) + Send>,
) -> oneshot::Receiver<Result<Box<dyn ScreenCaptureStream>>> {
    let (tx, rx) = oneshot::channel();
    let state = Rc::new(RefCell::new(Some((tx, frame))));
    let handler = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        let Some((tx, frame)) = state.borrow_mut().take() else { return };
        // SAFETY: ScreenCaptureKit hands either content or an error; both are read here only.
        let content = match unsafe { (content.as_ref(), error.as_ref()) } {
            (_, Some(error)) => {
                _ = tx.send(Err(anyhow!("screen capture: {}", error.localizedDescription())));
                return;
            }
            (Some(content), None) => content,
            (None, None) => {
                _ = tx.send(Err(anyhow!("screen capture: no content")));
                return;
            }
        };
        // SAFETY: as in get_sources; the filter is made from what this content lists.
        let filter = unsafe {
            match target {
                CaptureTarget::Display(id) => content.displays().into_iter().find(|d| d.displayID() == id).map(|display| {
                    SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &NSArray::<SCWindow>::new())
                }),
                CaptureTarget::Window(id) => content.windows().into_iter().find(|w| w.windowID() == id).map(|window| {
                    SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window)
                }),
            }
        };
        let Some(filter) = filter else {
            _ = tx.send(Err(anyhow!("screen capture: {target:?} is gone")));
            return;
        };
        // SAFETY: ScreenCaptureKit setup on objects made here, as `stream` does.
        unsafe {
            let configuration = SCStreamConfiguration::new();
            configuration.setScalesToFit(true);
            configuration.setWidth(settings.width as usize);
            configuration.setHeight(settings.height as usize);
            configuration.setPixelFormat(settings.pixel_format);
            configuration.setShowsCursor(settings.shows_cursor);
            configuration.setQueueDepth(3);
            configuration.setMinimumFrameInterval(objc2_core_media::CMTime {
                value: 1,
                timescale: settings.fps.max(1) as i32,
                flags: objc2_core_media::CMTimeFlags::Valid,
                epoch: 0,
            });
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &configuration, None);
            let output = StreamOutput::new(frame);
            if let Err(error) = stream.addStreamOutput_type_sampleHandlerQueue_error(ProtocolObject::from_ref(&*output), SCStreamOutputType::Screen, None) {
                _ = tx.send(Err(anyhow!("screen capture output: {}", error.localizedDescription())));
                return;
            }
            let id = match target { CaptureTarget::Display(id) | CaptureTarget::Window(id) => id as u64 };
            let meta = SourceMetadata { id, label: None, is_main: None, resolution: size(DevicePixels(settings.width as i32), DevicePixels(settings.height as i32)) };
            let started = Rc::new(RefCell::new(Some((tx, stream.clone(), output))));
            let on_start = RcBlock::new(move |error: *mut NSError| {
                let Some((tx, stream, output)) = started.borrow_mut().take() else { return };
                _ = tx.send(match error.as_ref() {
                    Some(error) => Err(anyhow!("screen capture start: {}", error.localizedDescription())),
                    None => Ok(Box::new(MacScreenCaptureStream { meta: meta.clone(), sc_stream: stream, sc_stream_output: output }) as Box<dyn ScreenCaptureStream>),
                });
            });
            stream.startCaptureWithCompletionHandler(Some(&on_start));
        }
    });
    // SAFETY: as in get_sources.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, true, &handler);
    }
    rx
}
