use bevy::prelude::*;

#[derive(Component, Clone, Debug)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialKind {
    Concrete,
    Glass,
    Metal,
    Composite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceRole {
    Wall,
    Floor,
    Window,
    Beam,
    Roof,
    Door,
    Prop,
}

#[derive(Component, Clone, Debug)]
pub struct BuildingPiece {
    pub name: String,
    pub role: PieceRole,
    pub storey: i32,
}

#[derive(Component, Clone, Debug)]
pub struct Supports(pub Vec<Entity>);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    Aggressive,
    Defensive,
    Follow,
    Hold,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DrugLevels {
    pub adrenaline: f32,
    pub perception: f32,
    pub intelligence: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct MoveOrder {
    pub point: Vec3,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct AimOrder {
    pub point: Vec3,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Firing;

#[derive(Component, Clone, Copy, Debug)]
pub struct Selection;

#[derive(Component, Clone, Debug)]
pub struct SquadMember {
    pub id: String,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct FollowLeader;

#[derive(Component, Clone, Debug)]
pub struct MissionTarget(pub String);

#[derive(Component, Clone, Copy, Debug)]
pub struct HasPersuadertron;

#[derive(Component, Clone, Copy, Debug)]
pub struct Follower {
    pub owner: Entity,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct PermanentAsset;

#[derive(Component, Clone, Copy, Debug)]
pub struct Vehicle;

#[derive(Component, Clone, Copy, Debug)]
pub struct Seat;

#[derive(Component, Clone, Copy, Debug)]
pub struct Civilian;

#[derive(Component, Clone, Copy, Debug)]
pub struct Police;

#[derive(Component, Clone, Copy, Debug)]
pub struct Hostile;

#[derive(Component, Clone, Copy, Debug)]
pub struct Door {
    pub cell: IVec2,
    pub open: bool,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct CommandeerOrder {
    pub vehicle: Entity,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Storey(pub i32);

#[derive(Resource, Clone, Copy, Debug)]
pub struct CollapseEnabled(pub bool);
