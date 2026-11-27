#![cfg(feature = "derive")]

#[test]
fn rejects_invalid_field_finder_and_primary_key_options() {
    let tests = trybuild::TestCases::new();
    tests.compile_fail("tests/ui/field_find_by_rejects_value.rs");
    tests.compile_fail("tests/ui/model_find_by_requires_fields.rs");
    tests.compile_fail("tests/ui/model_find_by_rejects_unknown_field.rs");
    tests.compile_fail("tests/ui/model_index_rejects_unknown_field.rs");
    tests.compile_fail("tests/ui/field_index_rejects_arguments.rs");
    tests.compile_fail("tests/ui/field_find_json_is_rejected.rs");
    tests.compile_fail("tests/ui/model_find_json_requires_arguments.rs");
    tests.compile_fail("tests/ui/model_find_json_requires_json_field.rs");
    tests.compile_fail("tests/ui/ignored_field_rejects_mapping_attributes.rs");
    tests.pass("tests/ui/ignored_field_uses_default.rs");
    tests.compile_fail("tests/ui/auto_increment_requires_primary_key.rs");
    tests.compile_fail("tests/ui/string_length_requires_string.rs");
    tests.compile_fail("tests/ui/string_text_requires_string.rs");
    tests.compile_fail("tests/ui/string_length_and_text_conflict.rs");
}
