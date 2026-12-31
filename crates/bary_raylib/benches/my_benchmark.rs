use bary_sim::{WorldDelta::PhysicsTick, *};
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn run_for_one_hour(world: &mut World) {
    let ticks = TICKS_PER_SECOND * 3600;
    for _ in 0..ticks {
        apply_delta(world, PhysicsTick);
    }
}

fn criterion_benchmark(c: &mut Criterion) {
    let mut world = WorldBuilder::new()
        .test_assets()
        .blueprint("pollux")
        .spawn("pollux", "polly", (0.0, 0.0, 0.0), true)
        .waypoint("polly", (100.0, 200.0, 0.0))
        .build();

    c.bench_function("world_update_pollux", |b| {
        b.iter(|| black_box(apply_delta(&mut world, PhysicsTick)))
    });

    c.bench_function("run_for_one_hour", |b| {
        b.iter(|| black_box(run_for_one_hour(&mut world)))
    });

    let mut world = WorldBuilder::new()
        .test_assets()
        .blueprint("bellerophon")
        .spawn("bellerophon", "billy", (0.0, 0.0, 0.0), true)
        .waypoint("billy", (100.0, 200.0, 0.0))
        .build();

    c.bench_function("world_update_bellerophon", |b| {
        b.iter(|| black_box(apply_delta(&mut world, PhysicsTick)))
    });
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
