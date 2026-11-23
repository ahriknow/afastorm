use afastorm::Model;

#[derive(Default)]
struct LocalState(String);

#[derive(Model)]
struct User {
    #[orm(ignore)]
    local_state: LocalState,
}

fn main() {}
