use afastorm::Model;

#[derive(Model)]
struct InvalidVersion {
    #[orm(version)]
    version: f64,
}

fn main() {}
