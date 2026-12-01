//! An `Animator` -> `eng_scene::SceneAnimator`: the states of its controller's base layer
//! whose clips the import list converted, the default state, and each state's exit-time
//! transition (one without conditions: after `m_ExitTime` clip lengths, cross-fade to its
//! destination over `m_TransitionDuration`, seconds when `m_HasFixedDuration`, else lengths of
//! the source state).
//!
//! That is the whole state machine of an animator driven by code (`Animator.Play`): no
//! parameters, conditions, any-state transitions, sub-state machines, blend trees or extra
//! layers are carried over; each one left out is reported.

use bevy::prelude::*;
use eng_scene::{SceneAnimState, SceneAnimator, SceneStateExit};

use super::graph::UnityFile;
use super::import::Importer;
use super::value::{flag, local_ref};
use super::yaml::Value;

const CONTROLLER: i64 = 91;

pub fn insert(importer: &mut Importer, entity: Entity, body: &Value, name: &str) -> Result<(), String> {
    let guid = body.get("m_Controller").and_then(Value::object_ref).filter(|r| !r.is_null()).and_then(|r| r.guid);
    let Some(guid) = guid else {
        importer.report.notes.push(format!("{name:?}: Animator without a controller left out"));
        return Ok(());
    };
    if !flag(body, "m_Enabled", true) {
        importer.report.notes.push(format!("{name:?}: disabled Animator left out"));
        return Ok(());
    }
    let source = importer.project.path(&guid).ok_or_else(|| format!("{name:?}: controller {guid} not in the project"))?.to_owned();
    let file = UnityFile::new(importer.project.documents(&source)?);
    let (animator, notes) = read(importer, &file, &source)?;
    for note in notes {
        if !importer.report.notes.contains(&note) {
            importer.report.notes.push(note);
        }
    }
    if animator.states.is_empty() {
        importer.report.notes.push(format!("{name:?}: no state of {source} has a converted clip"));
        return Ok(());
    }
    importer.writer.world().entity_mut(entity).insert(animator);
    Ok(())
}

fn read(importer: &Importer, file: &UnityFile, source: &str) -> Result<(SceneAnimator, Vec<String>), String> {
    let mut notes = Vec::new();
    let controller = file.first_of(CONTROLLER).ok_or_else(|| format!("{source}: no AnimatorController"))?;
    let layers = controller.body.get("m_AnimatorLayers").map(Value::seq).unwrap_or_default();
    let layer = layers.first().ok_or_else(|| format!("{source}: no layer"))?;
    if layers.len() > 1 {
        notes.push(format!("{source}: {} layers, the base one kept", layers.len()));
    }
    if !controller.body.get("m_AnimatorParameters").map(Value::seq).unwrap_or_default().is_empty() {
        notes.push(format!("{source}: parameters left out"));
    }
    let machine = file.get(local_ref(layer, "m_StateMachine")).ok_or_else(|| format!("{source}: no state machine"))?;
    for key in ["m_AnyStateTransitions", "m_ChildStateMachines"] {
        if !machine.body.get(key).map(Value::seq).unwrap_or_default().is_empty() {
            notes.push(format!("{source}: {key} left out"));
        }
    }
    let ids: Vec<i64> = machine.body.get("m_ChildStates").map(Value::seq).unwrap_or_default().iter().map(|child| local_ref(child, "m_State")).collect();
    // States whose clip was converted, by file id.
    let mut kept: Vec<(i64, SceneAnimState)> = Vec::new();
    for id in &ids {
        let state = file.get(*id).ok_or_else(|| format!("{source}: missing state {id}"))?;
        let name = state.body.get("m_Name").and_then(Value::str).unwrap_or_default().to_owned();
        let motion = state.body.get("m_Motion").and_then(Value::object_ref).and_then(|r| r.guid);
        let Some(clip) = motion.and_then(|guid| importer.clips.get(&guid)) else {
            notes.push(format!("{source}: state {name:?} left out (its motion is not a converted clip)"));
            continue;
        };
        let speed = state.body.get("m_Speed").and_then(Value::f32).unwrap_or(1.0);
        kept.push((*id, SceneAnimState { name, clip: clip.target.clone(), length: clip.length, speed, looping: clip.looping, exit: None }));
    }
    let index_of = |id: i64| kept.iter().position(|(kept_id, _)| *kept_id == id);
    let mut exits = Vec::new();
    for (id, state) in &kept {
        let body = &file.get(*id).unwrap().body;
        for transition in body.get("m_Transitions").map(Value::seq).unwrap_or_default() {
            let Some(transition) = transition.get("fileID").and_then(Value::i64).and_then(|t| file.get(t)) else { continue };
            let t = &transition.body;
            let conditions = !t.get("m_Conditions").map(Value::seq).unwrap_or_default().is_empty();
            if conditions || !flag(t, "m_HasExitTime", false) || exits.iter().any(|(from, _)| from == id) {
                notes.push(format!("{source}: a transition from {:?} left out (conditions or no exit time)", state.name));
                continue;
            }
            let Some(to) = index_of(local_ref(t, "m_DstState")) else {
                notes.push(format!("{source}: a transition from {:?} to a left-out state", state.name));
                continue;
            };
            let time = t.get("m_ExitTime").and_then(Value::f32).unwrap_or(1.0);
            let mut duration = t.get("m_TransitionDuration").and_then(Value::f32).unwrap_or(0.0);
            if !flag(t, "m_HasFixedDuration", true) {
                duration *= state.length / state.speed.abs().max(1e-6);
            }
            exits.push((*id, SceneStateExit { to, time, duration }));
        }
    }
    let default = index_of(local_ref(&machine.body, "m_DefaultState")).unwrap_or(0);
    let states = kept
        .into_iter()
        .map(|(id, mut state)| {
            state.exit = exits.iter().find(|(from, _)| *from == id).map(|(_, exit)| *exit);
            state
        })
        .collect();
    Ok((SceneAnimator { states, default }, notes))
}
