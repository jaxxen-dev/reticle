/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use std::ffi::OsString;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction};
use reticle_core::instance::Instance;
use reticle_core::raster::{Canvas, Position, Rect};
use reticle_core::{Crosshair, LoadError, paths, presets};
use rustix::fs::inotify;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_shm, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

pub const NAMESPACE: &str = "reticle";

pub enum Source {
    /// The active crosshair file, or the default preset while there is none.
    Active,
    File(PathBuf),
    Preset(Crosshair),
}

pub struct Options {
    pub output: Option<String>,
    pub source: Source,
    pub position: Position,
}

struct Watch {
    path: PathBuf,
    fallback: Option<Crosshair>,
}

impl Watch {
    fn load(&self) -> Result<Crosshair> {
        match Crosshair::load(&self.path) {
            Ok(crosshair) => Ok(crosshair),
            Err(LoadError::Io(e))
                if e.kind() == io::ErrorKind::NotFound && self.fallback.is_some() =>
            {
                Ok(self.fallback.clone().expect("checked above"))
            }
            Err(e) => Err(anyhow!("{}: {e}", self.path.display())),
        }
    }
}

struct Surface {
    layer: LayerSurface,
    viewport: Option<WpViewport>,
    fractional: Option<WpFractionalScaleV1>,
    size: Option<(u32, u32)>,
    preferred_scale: Option<u32>,
    integer_scale: i32,
    buffer: Option<Frame>,
}

struct Frame {
    buffer: Buffer,
    width: u32,
    height: u32,
    drawn: Rect,
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(viewport) = self.viewport.take() {
            viewport.destroy();
        }
        if let Some(fractional) = self.fractional.take() {
            fractional.destroy();
        }
    }
}

struct Overlay {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    fractional_manager: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    target: Option<String>,
    position: Position,
    crosshair: Crosshair,
    watch: Option<Watch>,
    surface: Option<Surface>,
    hidden: bool,
    qh: QueueHandle<Overlay>,
    handle: LoopHandle<'static, Overlay>,
    stop: LoopSignal,
    failure: Option<anyhow::Error>,
}

pub fn run(options: Options) -> Result<()> {
    let mut event_loop: EventLoop<'static, Overlay> =
        EventLoop::try_new().context("could not create the event loop")?;
    let handle = event_loop.handle();

    // Block SIGUSR1 before the PID is published, so an early toggle cannot kill us.
    let signals = Signals::new(&[Signal::SIGUSR1]).context("could not listen for signals")?;
    handle
        .insert_source(signals, |_, _, overlay| overlay.toggle())
        .map_err(|e| anyhow!("could not listen for signals: {}", e.error))?;

    let Some(_instance) = Instance::claim().context("could not create the instance lock")? else {
        bail!("reticle is already running on this display; use `reticle toggle` or `reticle stop`");
    };

    let (crosshair, watch) = match options.source {
        Source::Preset(crosshair) => (crosshair, None),
        Source::File(path) => {
            let watch = Watch {
                path,
                fallback: None,
            };
            (watch.load()?, Some(watch))
        }
        Source::Active => {
            let watch = Watch {
                path: paths::active_crosshair().context("could not find the active crosshair")?,
                fallback: Some(presets::default()),
            };
            (watch.load()?, Some(watch))
        }
    };

    let conn =
        Connection::connect_to_env().context("could not connect to the Wayland compositor")?;
    let (globals, mut queue) =
        registry_queue_init(&conn).context("could not list the compositor's globals")?;
    let qh = queue.handle();

    let compositor =
        CompositorState::bind(&globals, &qh).context("the compositor has no wl_compositor")?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .context("the compositor does not support wlr-layer-shell, which reticle needs to draw over other windows")?;
    let shm = Shm::bind(&globals, &qh).context("the compositor has no wl_shm")?;
    let pool = SlotPool::new(4096, &shm).context("could not create a shared memory pool")?;

    let mut overlay = Overlay {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        shm,
        pool,
        fractional_manager: globals.bind(&qh, 1..=1, ()).ok(),
        viewporter: globals.bind(&qh, 1..=1, ()).ok(),
        target: options.output,
        position: options.position,
        crosshair,
        watch: None,
        surface: None,
        hidden: false,
        qh: qh.clone(),
        handle: handle.clone(),
        stop: event_loop.get_signal(),
        failure: None,
    };

    queue
        .roundtrip(&mut overlay)
        .context("lost the Wayland connection")?;
    queue
        .roundtrip(&mut overlay)
        .context("lost the Wayland connection")?;

    if let Some(name) = &overlay.target
        && overlay.find_output(name).is_none()
    {
        let names: Vec<String> = overlay.output_names();
        bail!(
            "there is no output named {name:?}; outputs: {}",
            names.join(", ")
        );
    }

    if let Some(watch) = watch {
        overlay.watch_file(&watch)?;
        overlay.watch = Some(watch);
    }

    WaylandSource::new(conn, queue)
        .insert(handle)
        .map_err(|e| anyhow!("could not watch the Wayland connection: {}", e.error))?;

    overlay.show();
    event_loop
        .run(None, &mut overlay, |_| {})
        .context("the event loop failed")?;

    match overlay.failure.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

impl Overlay {
    fn output_names(&self) -> Vec<String> {
        self.outputs
            .outputs()
            .filter_map(|o| self.outputs.info(&o)?.name)
            .collect()
    }

    fn find_output(&self, name: &str) -> Option<wl_output::WlOutput> {
        self.outputs
            .outputs()
            .find(|o| self.outputs.info(o).and_then(|i| i.name).as_deref() == Some(name))
    }

    fn fail(&mut self, error: anyhow::Error) {
        self.failure = Some(error);
        self.stop.stop();
    }

    fn watch_file(&self, watch: &Watch) -> Result<()> {
        let dir = match watch.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir.to_owned(),
            _ => PathBuf::from("."),
        };
        if watch.fallback.is_some() {
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("could not create {}", dir.display()))?;
        }
        let name: OsString = watch
            .path
            .file_name()
            .context("the crosshair path has no file name")?
            .to_owned();

        let fd: OwnedFd =
            inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)
                .context("could not start watching for crosshair changes")?;
        inotify::add_watch(
            &fd,
            &dir,
            inotify::WatchFlags::CLOSE_WRITE
                | inotify::WatchFlags::MOVED_TO
                | inotify::WatchFlags::MOVED_FROM
                | inotify::WatchFlags::DELETE
                | inotify::WatchFlags::CREATE,
        )
        .with_context(|| format!("could not watch {}", dir.display()))?;

        self.handle
            .insert_source(
                Generic::new(fd, Interest::READ, Mode::Level),
                move |_, fd, overlay| {
                    let mut buf = [MaybeUninit::uninit(); 4096];
                    let mut reader = inotify::Reader::new(&**fd, &mut buf);
                    let mut changed = false;
                    loop {
                        match reader.next() {
                            Ok(event) => {
                                changed |= event
                                    .file_name()
                                    .is_some_and(|n| n.to_bytes() == name.as_bytes());
                            }
                            Err(rustix::io::Errno::AGAIN) => break,
                            Err(e) => return Err(e.into()),
                        }
                    }
                    if changed {
                        overlay.reload();
                    }
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|e| anyhow!("could not watch for crosshair changes: {}", e.error))?;
        Ok(())
    }

    fn reload(&mut self) {
        let Some(watch) = &self.watch else { return };
        match watch.load() {
            Ok(crosshair) if crosshair != self.crosshair => {
                self.crosshair = crosshair;
                self.draw();
            }
            Ok(_) => {}
            Err(e) => eprintln!("reticle: keeping the current crosshair: {e:#}"),
        }
    }

    fn toggle(&mut self) {
        self.hidden = !self.hidden;
        if self.hidden {
            self.surface = None;
        } else {
            self.show();
        }
    }

    fn show_later(&self, delay: Duration) {
        let _ = self
            .handle
            .insert_source(Timer::from_duration(delay), |_, _, overlay| {
                overlay.show();
                TimeoutAction::Drop
            });
    }

    fn show(&mut self) {
        let qh = &self.qh.clone();
        if self.hidden || self.surface.is_some() || self.outputs.outputs().next().is_none() {
            return;
        }
        let output = match &self.target {
            Some(name) => match self.find_output(name) {
                Some(output) => Some(output),
                None => return,
            },
            None => None,
        };

        let wl_surface = self.compositor.create_surface(qh);
        match Region::new(&self.compositor) {
            Ok(empty) => wl_surface.set_input_region(Some(empty.wl_region())),
            Err(e) => return self.fail(anyhow!("could not make the overlay click-through: {e}")),
        }

        let layer = self.layer_shell.create_layer_surface(
            qh,
            wl_surface,
            Layer::Overlay,
            Some(NAMESPACE),
            output.as_ref(),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, 0);

        let fractional = self
            .fractional_manager
            .as_ref()
            .map(|m| m.get_fractional_scale(layer.wl_surface(), qh, ()));
        let viewport = self
            .viewporter
            .as_ref()
            .map(|v| v.get_viewport(layer.wl_surface(), qh, ()));
        layer.commit();

        self.surface = Some(Surface {
            layer,
            viewport,
            fractional,
            size: None,
            preferred_scale: None,
            integer_scale: 1,
            buffer: None,
        });
    }

    fn draw(&mut self) {
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let Some((width, height)) = surface.size.filter(|&(w, h)| w > 0 && h > 0) else {
            return;
        };
        let wl_surface = surface.layer.wl_surface().clone();

        let (buffer_width, buffer_height) = match &surface.viewport {
            Some(viewport) => {
                let scale = surface
                    .preferred_scale
                    .unwrap_or(surface.integer_scale.max(1) as u32 * 120);
                viewport.set_destination(width as i32, height as i32);
                wl_surface.set_buffer_scale(1);
                ((width * scale + 60) / 120, (height * scale + 60) / 120)
            }
            None => {
                let scale = surface.integer_scale.max(1);
                wl_surface.set_buffer_scale(scale);
                (width * scale as u32, height * scale as u32)
            }
        };

        let reusable = surface.buffer.as_ref().is_some_and(|f| {
            f.width == buffer_width
                && f.height == buffer_height
                && f.buffer.canvas(&mut self.pool).is_some()
        });

        let damage = if reusable {
            let frame = surface.buffer.as_mut().expect("checked above");
            let data = frame.buffer.canvas(&mut self.pool).expect("checked above");
            let mut canvas = Canvas {
                data,
                width: buffer_width,
                height: buffer_height,
            };
            canvas.clear(frame.drawn);
            let drawn = canvas.draw(&self.crosshair, self.position);
            let damage = frame.drawn.union(drawn);
            frame.drawn = drawn;
            damage
        } else {
            let stride = buffer_width as i32 * 4;
            let created = self.pool.create_buffer(
                buffer_width as i32,
                buffer_height as i32,
                stride,
                wl_shm::Format::Argb8888,
            );
            let (buffer, data) = match created {
                Ok(created) => created,
                Err(e) => {
                    return self.fail(anyhow!(
                        "could not allocate a {buffer_width}x{buffer_height} buffer: {e}"
                    ));
                }
            };
            data.fill(0);
            let mut canvas = Canvas {
                data,
                width: buffer_width,
                height: buffer_height,
            };
            let drawn = canvas.draw(&self.crosshair, self.position);
            let surface = self.surface.as_mut().expect("checked above");
            surface.buffer = Some(Frame {
                buffer,
                width: buffer_width,
                height: buffer_height,
                drawn,
            });
            Rect {
                x: 0,
                y: 0,
                width: i64::from(buffer_width),
                height: i64::from(buffer_height),
            }
        };

        let surface = self.surface.as_mut().expect("checked above");
        let frame = surface.buffer.as_ref().expect("drawn above");
        if !damage.is_empty() {
            wl_surface.damage_buffer(
                damage.x as i32,
                damage.y as i32,
                damage.width as i32,
                damage.height as i32,
            );
        }
        if let Err(e) = frame.buffer.attach_to(&wl_surface) {
            return self.fail(anyhow!("could not attach the overlay buffer: {e:?}"));
        }
        wl_surface.commit();
    }

    fn surface_for(&mut self, wl_surface: &wl_surface::WlSurface) -> Option<&mut Surface> {
        self.surface
            .as_mut()
            .filter(|s| s.layer.wl_surface() == wl_surface)
    }
}

impl CompositorHandler for Overlay {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        factor: i32,
    ) {
        if let Some(surface) = self.surface_for(surface) {
            surface.integer_scale = factor;
            if surface.preferred_scale.is_none() {
                self.draw();
            }
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Overlay {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.show();
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.show();
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for Overlay {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.surface.as_ref().is_some_and(|s| &s.layer == layer) {
            self.surface = None;
            self.show_later(Duration::from_millis(500));
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(surface) = self.surface_for(layer.wl_surface()) {
            surface.size = Some(configure.new_size);
            self.draw();
        }
    }
}

impl ShmHandler for Overlay {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl Dispatch<WpFractionalScaleV1, ()> for Overlay {
    fn event(
        overlay: &mut Self,
        proxy: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wp_fractional_scale_v1::Event::PreferredScale { scale } = event else {
            return;
        };
        if let Some(surface) = overlay
            .surface
            .as_mut()
            .filter(|s| s.fractional.as_ref() == Some(proxy))
            && surface.preferred_scale != Some(scale)
        {
            surface.preferred_scale = Some(scale);
            overlay.draw();
        }
    }
}

delegate_noop!(Overlay: WpFractionalScaleManagerV1);
delegate_noop!(Overlay: WpViewporter);
delegate_noop!(Overlay: ignore WpViewport);

delegate_registry!(Overlay);

impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

smithay_client_toolkit::delegate_dispatch2!(Overlay);
