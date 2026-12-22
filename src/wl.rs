use crate::ui::App;
use std::{fs, os::fd::AsFd};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, protocol::*, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

struct St { app: App, w: i32, h: i32, dirty: bool, ready: bool, quit: bool, pos: (f64, f64), down: Option<(f64, bool)> }

impl St {
    fn press(&mut self) { self.down = Some((self.pos.1, false)); }
    fn motion(&mut self, x: f64, y: f64) {
        self.pos = (x, y);
        if let Some((start, moved)) = self.down {
            if moved || (y - start).abs() > 12.0 {
                let s = self.w.min(self.h) as f32 / 400.0;
                self.app.drag((y - start) as f32 / s);
                self.down = Some((y, true));
                self.dirty = true;
            }
        }
    }
    fn release(&mut self) {
        if let Some((_, false)) = self.down.take() { self.app.tap(self.pos.0 as f32, self.pos.1 as f32); self.dirty = true; }
    }
}

macro_rules! on {
    ($t:ty, $u:ty, |$s:ident, $p:ident, $e:ident, $q:ident| $b:block) => {
        impl Dispatch<$t, $u> for St {
            #[allow(unused_variables)]
            fn event($s: &mut Self, $p: &$t, $e: <$t as wayland_client::Proxy>::Event, _: &$u, _: &Connection, $q: &QueueHandle<Self>) $b
        }
    };
}
on!(wl_registry::WlRegistry, GlobalListContents, |s, p, e, q| {});
on!(xdg_wm_base::XdgWmBase, (), |s, p, e, q| { if let xdg_wm_base::Event::Ping { serial } = e { p.pong(serial) } });
on!(xdg_surface::XdgSurface, (), |s, p, e, q| { if let xdg_surface::Event::Configure { serial } = e { p.ack_configure(serial); s.ready = true; s.dirty = true; } });
on!(xdg_toplevel::XdgToplevel, (), |s, p, e, q| {
    match e {
        xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => { s.w = width; s.h = height; }
        xdg_toplevel::Event::Close => s.quit = true,
        _ => {}
    }
});
on!(wl_buffer::WlBuffer, (), |s, p, e, q| { if let wl_buffer::Event::Release = e { p.destroy() } });
on!(wl_seat::WlSeat, (), |s, p, e, q| {
    if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e {
        if c.contains(wl_seat::Capability::Touch) { p.get_touch(q, ()); }
        if c.contains(wl_seat::Capability::Pointer) { p.get_pointer(q, ()); }
    }
});
on!(wl_touch::WlTouch, (), |s, p, e, q| {
    match e {
        wl_touch::Event::Down { x, y, .. } => { s.pos = (x, y); s.press(); }
        wl_touch::Event::Motion { x, y, .. } => s.motion(x, y),
        wl_touch::Event::Up { .. } => s.release(),
        _ => {}
    }
});
on!(wl_pointer::WlPointer, (), |s, p, e, q| {
    match e {
        wl_pointer::Event::Enter { surface_x, surface_y, .. } => s.pos = (surface_x, surface_y),
        wl_pointer::Event::Motion { surface_x, surface_y, .. } => s.motion(surface_x, surface_y),
        wl_pointer::Event::Button { state: WEnum::Value(st), .. } => if st == wl_pointer::ButtonState::Pressed { s.press() } else { s.release() },
        wl_pointer::Event::Axis { value, .. } => { s.app.drag(-value as f32 * 3.0); s.dirty = true; }
        _ => {}
    }
});
delegate_noop!(St: wl_compositor::WlCompositor);
delegate_noop!(St: ignore wl_shm::WlShm);
delegate_noop!(St: wl_shm_pool::WlShmPool);
delegate_noop!(St: ignore wl_surface::WlSurface);

pub fn run(app: App) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (g, mut queue) = registry_queue_init::<St>(&conn)?;
    let q = queue.handle();
    let comp: wl_compositor::WlCompositor = g.bind(&q, 1..=4, ())?;
    let shm: wl_shm::WlShm = g.bind(&q, 1..=1, ())?;
    let wm: xdg_wm_base::XdgWmBase = g.bind(&q, 1..=1, ())?;
    let _seat: wl_seat::WlSeat = g.bind(&q, 1..=4, ())?;
    let surface = comp.create_surface(&q, ());
    let top = wm.get_xdg_surface(&surface, &q, ()).get_toplevel(&q, ());
    top.set_title("Furo".into());
    top.set_app_id("furo".into());
    surface.commit();
    let mut st = St { app, w: 720, h: 1600, dirty: false, ready: false, quit: false, pos: (0.0, 0.0), down: None };
    let path = std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR")?).join(format!("furo-{}", std::process::id()));
    while !st.quit {
        if st.dirty && st.ready {
            st.dirty = false;
            let (w, h) = (st.w, st.h);
            let mut pm = tiny_skia::Pixmap::new(w as u32, h as u32).ok_or("tamanho")?;
            st.app.draw(&mut pm);
            let f = fs::File::options().read(true).write(true).create(true).truncate(true).open(&path)?;
            fs::remove_file(&path)?;
            f.set_len((w * h * 4) as u64)?;
            let mut map = unsafe { memmap2::MmapMut::map_mut(&f)? };
            for (d, s) in map.chunks_exact_mut(4).zip(pm.data().chunks_exact(4)) { d.copy_from_slice(&[s[2], s[1], s[0], 255]); }
            let pool = shm.create_pool(f.as_fd(), w * h * 4, &q, ());
            let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Xrgb8888, &q, ());
            pool.destroy();
            surface.attach(Some(&buf), 0, 0);
            surface.damage(0, 0, w, h);
            surface.commit();
        }
        queue.blocking_dispatch(&mut st)?;
    }
    Ok(())
}
