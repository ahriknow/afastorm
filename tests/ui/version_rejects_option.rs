use afastorm::Model;

#[derive(Model)]
struct InvalidOptionalVersion {
    #[orm(version)]
    version: Option<i64>,
}

fn main() {}
