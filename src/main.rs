mod demo_envs;
mod ship_behaviours;
mod ship_btrees;
mod ship_conditions;

fn main() -> std::io::Result<()> {
    demo_envs::run_camper_demo()
    //  cargo run --bin demo-play
}
