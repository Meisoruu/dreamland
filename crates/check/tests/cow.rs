//! Корова игры против Blender — и проверка самой проверки: испорченную модель она обязана заметить.

use std::path::PathBuf;

use dreamland_check::cow::{validate, validate_model};
use dreamland_core::mobs::cow::{COW, CowAnimation, Model};
use glam::{Quat, Vec3};

fn fresh() -> Model {
    Model::load(include_bytes!("../../core/data/Cow.glb")).unwrap()
}

#[test]
fn cow_is_the_same_as_in_blender() {
    let note = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/cow/source.local");
    let source = std::fs::read_to_string(note).ok().map(|s| PathBuf::from(s.trim()));
    let r = validate(source.as_deref());
    assert!(r.fails.is_empty(), "{}", r.text());
    assert_eq!((r.frames, r.halves, r.clips.len()), (1138, 1118, 20));
}

#[test]
fn cow_check_names_the_exact_place() {
    // Одно копыто в одном кадре сдвинуто на 0,034 — как в примере из задания
    let mut cow = fresh();
    let hoof = cow.joint("Hoof.FL").unwrap();
    let key = 17; // кадр 18
    cow.clips[CowAnimation::Walk as usize].tracks[hoof].at.as_mut().unwrap().values[key] += Vec3::new(0.0, 0.034, 0.0);
    let r = validate_model(&cow, None);
    let first = &r.fails[0];
    println!("{first}");
    assert!(first.starts_with("[FAIL] Cow animation mismatch\nClip: Walk\nFrame: 18\nBone: Hoof.FL\n"), "{first}");
    assert!(first.ends_with("Deviation: 0.034000"), "{first}");
}

#[test]
fn cow_check_sees_every_kind_of_damage() {
    let spoiled = |spoil: &dyn Fn(&mut Model)| {
        let mut cow = fresh();
        spoil(&mut cow);
        validate_model(&cow, None).fails.len()
    };
    let head = COW.joint("Head").unwrap();
    // Поворот на 0,2°, размер на 0,2 %, чужое лицо, сдвинутая вершина, вывернутый треугольник, съехавшая развёртка
    assert!(
        spoiled(&|c| {
            let turn = c.clips[CowAnimation::Moo as usize].tracks[head].turn.as_mut().unwrap();
            turn.values[40] *= Quat::from_rotation_x(0.2_f32.to_radians());
        }) > 0
    );
    assert!(spoiled(&|c| c.clips[0].tracks[head].size.as_mut().unwrap().values[3] *= 1.002) > 0);
    assert!(
        spoiled(&|c| {
            let mask = c.joint("Face.Sleep").unwrap();
            c.clips[CowAnimation::Run as usize].tracks[mask].size.as_mut().unwrap().values[5] = Vec3::ONE;
        }) > 0
    );
    assert!(spoiled(&|c| c.parts[0].vertices[7].at[1] += 0.002) > 0);
    assert!(spoiled(&|c| c.parts[0].index.swap(0, 1)) > 0);
    assert!(spoiled(&|c| c.parts[0].vertices[7].uv[0] = 1.0 - c.parts[0].vertices[7].uv[0]) > 0);
    assert!(spoiled(&|c| c.joints[head].inverse_bind.translation.x += 0.002) > 0);
}
