//! A virtual keyboard and mouse through the Linux kernel's uinput module. The
//! kernel removes both, and releases what they hold, when this process ends.
use super::keymap::{KeySyms, KeyType, Keymap};
use super::{Button, Device, Event, Stroke, Target, keys};
use anyhow::{Context, Result, ensure};
use evdev::{
    AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode, RelativeAxisCode,
    uinput::VirtualDevice,
};
use std::io::ErrorKind;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::{
    xinput::{self, ConnectionExt as _},
    xkb::{self, ConnectionExt as _},
    xproto::{ConnectionExt as _, ModMask},
};
use x11rb::rust_connection::RustConnection;

pub struct Virtual {
    keyboard: VirtualDevice,
    mouse: VirtualDevice,
    x: RustConnection,
    root: u32,
    names: [String; 2],
}

fn uinput_error(e: std::io::Error) -> anyhow::Error {
    let reason = match e.kind() {
        ErrorKind::NotFound => "The kernel module is not loaded".into(),
        ErrorKind::PermissionDenied => "This user may not open /dev/uinput".into(),
        _ => format!("Could not create the virtual devices: {e}"),
    };
    anyhow::anyhow!("{reason}. See \"AI input\" in docs/REFERENCE.md")
}

fn create(
    name: &str,
    keys: AttributeSet<KeyCode>,
    axes: Option<AttributeSet<RelativeAxisCode>>,
) -> std::io::Result<VirtualDevice> {
    let device = VirtualDevice::builder()?
        .name(name)
        .input_id(InputId::new(BusType::BUS_VIRTUAL, 0, 0, 1))
        .with_keys(&keys)?;
    match axes {
        Some(axes) => device.with_relative_axes(&axes)?.build(),
        None => device.build(),
    }
}

impl Virtual {
    /// The X server's own number for one of the devices, while it listens to it.
    /// It stops listening when the user switches to another login or console, and
    /// then a driver's input would go there.
    fn id(&self, name: &str) -> Result<Option<u16>> {
        let list = self
            .x
            .xinput_xi_query_device(xinput::Device::ALL)?
            .reply()?;
        let device = list
            .infos
            .iter()
            .find(|d| d.enabled && d.name == name.as_bytes());
        Ok(device.map(|d| d.deviceid))
    }

    fn ready(&self) -> Result<bool> {
        Ok(self.id(&self.names[0])?.is_some() && self.id(&self.names[1])?.is_some())
    }

    fn keymap(&self) -> Result<Keymap> {
        let id = self
            .id(&self.names[0])?
            .context("The desktop no longer sees the AI input keyboard")?;
        // The layout belongs to the keyboard, the active group to the session.
        let none = xkb::MapPart::from(0u16);
        let map = self
            .x
            .xkb_get_map(
                id,
                xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS,
                none,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                xkb::VMod::from(0u16),
                0,
                0,
                0,
                0,
                0,
                0,
            )?
            .reply()?;
        let types = map.map.types_rtrn.context("No key types")?;
        let keys = map.map.syms_rtrn.context("No key symbols")?;
        Ok(Keymap {
            first: map.first_key_sym,
            group: self.state()?.group.into(),
            types: types
                .into_iter()
                .map(|t| {
                    let used = t.map.into_iter().filter(|m| m.active);
                    KeyType(used.map(|m| (m.mods_mask.into(), m.level)).collect())
                })
                .collect(),
            keys: keys
                .into_iter()
                .map(|k| KeySyms {
                    types: k.kt_index,
                    group_info: k.group_info,
                    width: k.width,
                    syms: k.syms,
                })
                .collect(),
        })
    }

    fn state(&self) -> Result<xkb::GetStateReply> {
        let core = u16::from(xkb::ID::USE_CORE_KBD);
        Ok(self.x.xkb_get_state(core)?.reply()?)
    }
}

impl Device for Virtual {
    const NAME: &'static str = "uinput";

    fn open() -> Result<Self> {
        ensure!(
            !crate::linux::wayland(),
            "It needs an X11 session. Wayland does not tell this server which window would get the input"
        );
        let (x, screen) =
            RustConnection::connect(None).context("Could not connect to the X11 display")?;
        let root = x.setup().roots[screen].root;
        x.xinput_xi_query_version(2, 0)?
            .reply()
            .context("The X server has no XInput 2")?;
        let xkb = x.xkb_use_extension(1, 0)?.reply()?;
        ensure!(xkb.supported, "The X server has no XKB");

        // The process ID keeps two sessions from mistaking each other's devices.
        let names =
            ["keyboard", "mouse"].map(|kind| format!("AI input {kind} {}", std::process::id()));
        let keyboard = create(&names[0], keys::codes().map(KeyCode::new).collect(), None);
        let mouse = create(
            &names[1],
            [KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT, KeyCode::BTN_MIDDLE]
                .into_iter()
                .collect(),
            Some(FromIterator::from_iter([
                RelativeAxisCode::REL_X,
                RelativeAxisCode::REL_Y,
                RelativeAxisCode::REL_WHEEL,
                RelativeAxisCode::REL_HWHEEL,
            ])),
        );
        let device = Self {
            keyboard: keyboard.map_err(uinput_error)?,
            mouse: mouse.map_err(uinput_error)?,
            x,
            root,
            names,
        };
        let deadline = Instant::now() + Duration::from_secs(3);
        while !device.ready()? {
            ensure!(
                Instant::now() < deadline,
                "This X display does not use the virtual devices. Nested and remote displays such as Xvfb and VNC never do"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(device)
    }

    fn check(&mut self, _: Target) -> Result<()> {
        self.attached()
    }

    fn modifiers_down(&mut self) -> Result<bool> {
        let used = ModMask::SHIFT | ModMask::CONTROL | ModMask::M1 | ModMask::M4 | ModMask::M5;
        // This includes a key that Sticky Keys keeps down for the next one.
        Ok(u16::from(self.state()?.mods) & u16::from(used) != 0)
    }

    fn attached(&mut self) -> Result<()> {
        ensure!(
            self.ready()?,
            "This desktop no longer receives the virtual devices. The user may have switched to another session"
        );
        Ok(())
    }

    fn cursor(&mut self) -> Result<(i32, i32)> {
        let at = self.x.query_pointer(self.root)?.reply()?;
        Ok((at.root_x.into(), at.root_y.into()))
    }

    fn caps_lock(&mut self) -> Result<bool> {
        let locked = u16::from(self.state()?.locked_mods);
        Ok(locked & u16::from(ModMask::LOCK) != 0)
    }

    fn strokes(&mut self, text: &[char]) -> Result<Vec<Option<Stroke>>> {
        let keymap = self.keymap()?;
        Ok(text.iter().map(|c| keymap.stroke(*c)).collect())
    }

    fn send(&mut self, event: Event) -> Result<()> {
        let key = |code, down: bool| InputEvent::new(EventType::KEY.0, code, down.into());
        let axis = |code: RelativeAxisCode, n| InputEvent::new(EventType::RELATIVE.0, code.0, n);
        // The kernel ends each group of events with a sync event of its own.
        match event {
            Event::Key(k, down) => {
                let code = keys::code(k).context("Unknown key")?;
                self.keyboard.emit(&[key(code, down)])
            }
            Event::Button(button, down) => {
                let code = match button {
                    Button::Left => KeyCode::BTN_LEFT,
                    Button::Right => KeyCode::BTN_RIGHT,
                    Button::Middle => KeyCode::BTN_MIDDLE,
                };
                self.mouse.emit(&[key(code.0, down)])
            }
            Event::Move(x, y) => self.mouse.emit(&[
                axis(RelativeAxisCode::REL_X, x),
                axis(RelativeAxisCode::REL_Y, y),
            ]),
            // On a wheel, positive means away from the user.
            Event::Scroll(x, y) => self.mouse.emit(&[
                axis(RelativeAxisCode::REL_HWHEEL, x),
                axis(RelativeAxisCode::REL_WHEEL, -y),
            ]),
        }?;
        Ok(())
    }
}
