use std::{collections::HashMap, future::poll_fn, pin::Pin};

use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedVariant, Variant,
    export::futures_core::Stream, interface, object_server::SignalEmitter,
};

use crate::bus::{Action, Handler};

pub const ITEM_PATH: &str = "/StatusNotifierItem";
pub const MENU_PATH: &str = "/MenuBar";

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const QUIT: i32 = 1;
const ICON_SIDE: i32 = 32;

type Properties = HashMap<&'static str, Variant<'static>>;
type Entry = (i32, Properties, Vec<Variant<'static>>);

pub async fn keep_registered(connection: Connection) {
    if let Err(error) = watch(&connection).await {
        eprintln!("rustica: icono de bandeja no disponible: {error}");
    }
}

async fn watch(connection: &Connection) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, WATCHER)
        .build()?;
    let mut owners = MessageStream::for_match_rule(rule, connection, None).await?;
    let _ = register(connection).await;
    while let Some(message) = poll_fn(|context| Pin::new(&mut owners).poll_next(context)).await {
        let (_, _, owner): (String, String, String) = message?.body().deserialize()?;
        if !owner.is_empty() {
            let _ = register(connection).await;
        }
    }
    Ok(())
}

async fn register(connection: &Connection) -> zbus::Result<()> {
    let Some(name) = connection.unique_name() else {
        return Ok(());
    };
    connection
        .call_method(
            Some(WATCHER),
            WATCHER_PATH,
            Some(WATCHER),
            "RegisterStatusNotifierItem",
            &name.as_str(),
        )
        .await?;
    Ok(())
}

pub struct Item(pub Handler);

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, _x: i32, _y: i32) {
        (self.0)(Action::Show);
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn category(&self) -> &'static str {
        "ApplicationStatus"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn id(&self) -> &'static str {
        "rustica"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn title(&self) -> &'static str {
        "Rustica"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn status(&self) -> &'static str {
        "Active"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        vec![(ICON_SIDE, ICON_SIDE, icon(ICON_SIDE))]
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(MENU_PATH)
    }
}

pub struct Menu(pub Handler);

impl Menu {
    fn activate(&self, id: i32, event: &str) {
        if id == QUIT && event == "clicked" {
            (self.0)(Action::Quit);
        }
    }
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(out_args("revision", "layout"))]
    fn get_layout(&self, parent_id: i32, depth: i32, _names: Vec<String>) -> (u32, Entry) {
        (1, layout(parent_id, depth))
    }

    fn get_group_properties(&self, ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Properties)> {
        let ids = if ids.is_empty() { vec![0, QUIT] } else { ids };
        ids.into_iter().map(|id| (id, properties(id))).collect()
    }

    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<Variant<'static>> {
        properties(id)
            .remove(name)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(name.into()))
    }

    fn event(&self, id: i32, event: &str, _data: OwnedVariant, _time: u32) {
        self.activate(id, event);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedVariant, u32)>) -> Vec<i32> {
        for (id, event, _, _) in events {
            self.activate(id, &event);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    #[zbus(out_args("updates_needed", "id_errors"))]
    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;

    #[zbus(property(emits_changed_signal = "const"))]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn status(&self) -> &'static str {
        "normal"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn text_direction(&self) -> &'static str {
        "ltr"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

fn layout(id: i32, depth: i32) -> Entry {
    let children = if id == 0 && depth != 0 {
        vec![Variant::from((
            QUIT,
            properties(QUIT),
            Vec::<Variant<'static>>::new(),
        ))]
    } else {
        Vec::new()
    };
    (id, properties(id), children)
}

fn properties(id: i32) -> Properties {
    match id {
        0 => HashMap::from([("children-display", "submenu".into())]),
        QUIT => HashMap::from([("label", "Salir".into())]),
        _ => HashMap::new(),
    }
}

fn icon(side: i32) -> Vec<u8> {
    const ORANGE: [f32; 3] = [240.0, 138.0, 48.0];
    let centre = side as f32 / 2.0;
    let radius = centre - 1.0;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (x, y) = (x as f32 + 0.5 - centre, y as f32 + 0.5 - centre);
            let disc = (radius - x.hypot(y) + 0.5).clamp(0.0, 1.0);
            let left = x + radius * 0.32;
            let slope = (radius * 0.58 - x) * 0.5 - y.abs() * 0.87;
            let triangle = (left.min(slope) + 0.5).clamp(0.0, 1.0);
            pixels.push((disc * 255.0) as u8);
            pixels.extend(ORANGE.map(|channel| (channel * (1.0 - triangle)) as u8));
        }
    }
    pixels
}
