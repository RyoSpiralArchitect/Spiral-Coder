//! One-use browser references from a completed Observer delivery to its validated action.
use crate::tui::agent::observer_continuation::Dispatch;
use crate::work_budget::WorkState;
use ring::digest::{digest, Digest, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

enum Stage {
    Delivered(Digest),
    Ready(Dispatch),
}

struct Offer {
    task: String,
    request_count: usize,
    id: String,
    stage: Stage,
}

pub(super) fn reply_digest(reply: &str) -> Digest {
    digest(&SHA256, reply.trim().as_bytes())
}

fn reference() -> Option<String> {
    let mut bytes = [0u8; 16];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(format!("obs-{:032x}", u128::from_be_bytes(bytes)))
}

#[derive(Clone, Default)]
pub(super) struct Offers(Arc<Mutex<VecDeque<Offer>>>);

impl Offers {
    pub(super) fn delivered(
        &self,
        task: &WorkState,
        before: usize,
        role: &str,
        reply: &str,
    ) -> Option<String> {
        let Some((last, prior)) = task.requests.get(before..).and_then(|r| r.split_last()) else {
            return None;
        };
        // A completed reply belongs to the last wire attempt. Refuse ambiguous
        // concurrent completions; HTTP compatibility retries may precede it.
        if last.role != role
            || last.status != "completed"
            || !prior
                .iter()
                .all(|r| r.role == role && r.status.starts_with("http_") && r.duration_ms.is_some())
        {
            return None;
        }
        let mut offers = self.0.lock().unwrap();
        if offers
            .iter()
            .any(|o| o.task == task.task_id && o.request_count >= task.requests.len())
        {
            return None;
        }
        offers.retain(|offer| offer.task != task.task_id);
        if offers.len() >= 128 {
            offers.pop_front();
        }
        let id = reference()?;
        offers.push_back(Offer {
            task: task.task_id.clone(),
            request_count: task.requests.len(),
            id: id.clone(),
            stage: Stage::Delivered(reply_digest(reply)),
        });
        Some(id)
    }

    pub(super) fn resolve(
        &self,
        task: &WorkState,
        delivery_id: &str,
        reply: Digest,
        dispatch: Option<Dispatch>,
    ) -> Option<String> {
        let mut offers = self.0.lock().unwrap();
        let index = offers.iter().position(|o|
            o.task == task.task_id && o.request_count == task.requests.len() && o.id == delivery_id &&
            matches!(&o.stage, Stage::Delivered(delivered) if delivered.as_ref() == reply.as_ref())
        )?;
        let mut offer = offers.remove(index)?;
        let dispatch = dispatch?;
        let id = reference()?;
        offer.id = id.clone();
        offer.stage = Stage::Ready(dispatch);
        offers.push_back(offer);
        Some(id)
    }

    pub(super) fn take(&self, task: &WorkState, id: &str) -> Option<(Dispatch, usize)> {
        let mut offers = self.0.lock().unwrap();
        let i = offers.iter().position(|offer| {
            offer.task == task.task_id && offer.id == id && matches!(&offer.stage, Stage::Ready(_))
        })?;
        let offer = offers.remove(i)?;
        match offer.stage {
            Stage::Ready(dispatch) if offer.request_count == task.requests.len() => {
                Some((dispatch, offer.request_count))
            }
            _ => None,
        }
    }
}
