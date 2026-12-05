use bevy::prelude::*;

#[derive(Message, Clone, Debug)]
pub struct Damage {
    pub target: Entity,
    pub amount: f32,
}

#[derive(Message, Clone, Debug)]
pub struct Explosion {
    pub origin: Vec3,
    pub radius: f32,
    pub impulse: f32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WalkDirty {
    pub min: IVec2,
    pub max: IVec2,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct AlertPulse {
    pub amount: f32,
}

pub fn register(app: &mut App) {
    app.add_message::<Damage>()
        .add_message::<Explosion>()
        .add_message::<WalkDirty>()
        .add_message::<AlertPulse>();
}
