//! The city block's HUD: one help line, refreshed with the walker's gait, weapon, and lock,
//! and a weapon choice whose buttons equip the pistol or the rifle.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ActivateOnPress, Button};

use crate::agents::walker::{Gait, Walker};
use crate::combat::range::Weapon;

#[derive(Component)]
pub(crate) struct GaitReadout;

/// A HUD button that equips one weapon. Keys 1 and 2 do the same. It carries [`Hovered`], so
/// the walker can tell a click on it from a click on the street.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct WeaponChoice(pub(crate) Weapon);

const CHOSEN: Color = Color::srgb(0.08, 0.32, 0.3);
const OPEN: Color = Color::srgba(0.05, 0.06, 0.08, 0.72);
const INK: Color = Color::srgb(0.93, 0.95, 0.97);

fn hud_font() -> TextFont {
    TextFont {
        font_size: FontSize::Px(18.0),
        ..default()
    }
}

pub(crate) fn spawn_weapon_choice(mut commands: Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(16.0),
            left: Val::Px(16.0),
            column_gap: Val::Px(8.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(OPEN),
                Text::new("Weapon"),
                hud_font(),
                TextColor(INK),
            ));
            for (weapon, label) in [(Weapon::Pistol, "1  Pistol"), (Weapon::Rifle, "2  Rifle")] {
                row.spawn((
                    Button,
                    ActivateOnPress,
                    Hovered::default(),
                    WeaponChoice(weapon),
                    Node {
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(OPEN),
                ))
                .with_children(|button| {
                    button.spawn((Text::new(label), hud_font(), TextColor(INK)));
                });
            }
        });
}

pub(crate) fn on_weapon_choice(
    activate: On<Activate>,
    choices: Query<&WeaponChoice>,
    mut walkers: Query<&mut Walker>,
) {
    let Ok(choice) = choices.get(activate.entity) else {
        return;
    };
    for mut walker in &mut walkers {
        walker.weapon = choice.0;
    }
}

/// Fills the button of the equipped weapon, whichever way it was chosen.
pub(crate) fn show_weapon_choice(
    walker: Query<&Walker>,
    mut buttons: Query<(&WeaponChoice, &mut BackgroundColor)>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    for (choice, mut fill) in &mut buttons {
        let next = if choice.0 == walker.weapon {
            CHOSEN
        } else {
            OPEN
        };
        if fill.0 != next {
            fill.0 = next;
        }
    }
}

pub(crate) fn spawn_hint(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(16.0),
            left: Val::Px(16.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.72)),
        Text::new(
            "Left click or WASD to walk. R toggles run. Q and E turn the camera. F uses a door.",
        ),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.93, 0.95, 0.97)),
        GaitReadout,
    ));
}

pub(crate) fn refresh_hint(walker: Query<&Walker>, mut text: Query<&mut Text, With<GaitReadout>>) {
    let Ok(walker) = walker.single() else {
        return;
    };
    let mode = if walker.running { "run" } else { "walk" };
    let gait = match walker.gait {
        Gait::Idle => "standing",
        Gait::Walk => "walking",
        Gait::Run => "running",
    };
    for mut line in &mut text {
        let weapon = match walker.weapon {
            Weapon::Pistol => "pistol",
            Weapon::Rifle => "rifle",
        };
        let aim = if walker.lock.is_some() {
            "locked"
        } else {
            "no target"
        };
        *line = Text::new(format!(
            "WASD or left click walks. R run ({mode}). Q E turn. F door. 1 2 weapon. Right click locks, left click shoots ({weapon}, {aim}), Space shoots ahead. {gait}."
        ));
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    fn walker() -> Walker {
        Walker {
            running: false,
            destination: None,
            gait: Gait::Idle,
            facing: Vec3::Z,
            weapon: Weapon::Pistol,
            lock: None,
            fire_left: 0.0,
            shot: 0,
            moving_shot: false,
            aim_at: None,
            twist: 0.0,
            backward: false,
        }
    }

    #[test]
    fn the_rifle_button_equips_the_rifle_and_shows_it() {
        let mut app = App::new();
        app.add_observer(on_weapon_choice);
        let world = app.world_mut();
        let walker = world.spawn(walker()).id();
        let pistol = world
            .spawn((WeaponChoice(Weapon::Pistol), BackgroundColor(OPEN)))
            .id();
        let rifle = world
            .spawn((WeaponChoice(Weapon::Rifle), BackgroundColor(OPEN)))
            .id();

        world.trigger(Activate { entity: rifle });
        world.flush();
        assert_eq!(world.get::<Walker>(walker).unwrap().weapon, Weapon::Rifle);

        world.run_system_once(show_weapon_choice).unwrap();
        assert_eq!(world.get::<BackgroundColor>(rifle).unwrap().0, CHOSEN);
        assert_eq!(world.get::<BackgroundColor>(pistol).unwrap().0, OPEN);

        world.trigger(Activate { entity: pistol });
        world.flush();
        assert_eq!(world.get::<Walker>(walker).unwrap().weapon, Weapon::Pistol);
    }
}
