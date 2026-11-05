#![cfg(feature = "derive")]

#[test]
fn rejects_invalid_soft_delete_and_version_field_types() {
    let tests = trybuild::TestCases::new();
    tests.compile_fail("tests/ui/soft_delete_requires_option.rs");
    tests.compile_fail("tests/ui/version_requires_integer.rs");
    tests.compile_fail("tests/ui/version_rejects_option.rs");
    tests.compile_fail("tests/ui/typed_field_rejects_other_type.rs");
    tests.compile_fail("tests/ui/find_by_rejects_unknown_field.rs");
    tests.compile_fail("tests/ui/find_json_rejects_unknown_field.rs");
    tests.compile_fail("tests/ui/find_json_requires_json_field.rs");
}
