mod start;
mod auth;
mod forward;
mod stats;

use teloxide::{dispatching::dialogue::InMemStorage, prelude::*};
use teloxide::dispatching::UpdateHandler;

#[derive(Clone, Default)]
pub enum GlobalState {
    #[default]
    Start,
    Registration(auth::RegistrationState),
    Forward(forward::ForwardState)
}

pub type MyDialogue = Dialogue<GlobalState, InMemStorage<GlobalState>>;
pub type HandlerResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;
pub type HandlerError = Box<dyn std::error::Error + Send + Sync>;

pub fn schema() -> UpdateHandler<Box<dyn std::error::Error + Send + Sync>> {
    dptree::entry()
        .branch(start::schema())
        .branch(auth::schema())
        .branch(forward::schema())
        .branch(stats::schema())
}