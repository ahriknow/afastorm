use proc_macro::TokenStream;
use quote::{format_ident, quote};
use std::collections::{HashMap, HashSet};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Fields, LitStr, Token, Type,
    parse::{Parse, ParseStream},
    parse_macro_input,
    punctuated::Punctuated,
};

#[derive(Clone)]
enum DefaultSpec {
    Bool(bool),
    Integer(i64),
    String(String),
    Json(String),
    Uuid,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum FindJsonOperation {
    Eq,
    Ne,
    Contains,
    HasKey,
    HasAnyKeys,
    HasAllKeys,
    Gt,
    Gte,
    Lt,
    Lte,
    Like,
    StartsWith,
    EndsWith,
    StringContains,
}

struct FindJsonArguments {
    path: Vec<String>,
    operations: Vec<FindJsonOperation>,
}

struct IndexArguments {
    fields: Vec<syn::Ident>,
    unique: bool,
}

impl Parse for FindJsonArguments {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let content;
        syn::parenthesized!(content in input);
        let mut path = vec![content.parse::<syn::Ident>()?.unraw().to_string()];
        while content.peek(Token![.]) {
            content.parse::<Token![.]>()?;
            path.push(content.parse::<syn::Ident>()?.unraw().to_string());
        }
        let mut operations = Vec::new();
        if !content.is_empty() {
            content.parse::<Token![,]>()?;
            let names = Punctuated::<syn::Ident, Token![,]>::parse_terminated(&content)?;
            for name in names {
                let operation = match name.to_string().as_str() {
                    "eq" => FindJsonOperation::Eq,
                    "ne" => FindJsonOperation::Ne,
                    "contains" => FindJsonOperation::Contains,
                    "has_key" => FindJsonOperation::HasKey,
                    "has_any_keys" => FindJsonOperation::HasAnyKeys,
                    "has_all_keys" => FindJsonOperation::HasAllKeys,
                    "numeric_compare" => {
                        operations.extend([
                            FindJsonOperation::Gt,
                            FindJsonOperation::Gte,
                            FindJsonOperation::Lt,
                            FindJsonOperation::Lte,
                        ]);
                        continue;
                    }
                    "string_match" => {
                        operations.extend([
                            FindJsonOperation::Like,
                            FindJsonOperation::StartsWith,
                            FindJsonOperation::EndsWith,
                            FindJsonOperation::StringContains,
                        ]);
                        continue;
                    }
                    _ => {
                        return Err(syn::Error::new_spanned(
                            name,
                            "unsupported find_json operation",
                        ));
                    }
                };
                operations.push(operation);
            }
        }
        if path.is_empty() {
            return Err(syn::Error::new(
                content.span(),
                "find_json path cannot be empty",
            ));
        }
        if operations.is_empty() {
            return Err(syn::Error::new(
                content.span(),
                "find_json requires at least one operation",
            ));
        }
        Ok(Self { path, operations })
    }
}

#[proc_macro_derive(Model, attributes(orm))]
pub fn derive_model(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand_model(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand_model(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let visibility = input.vis.clone();
    let ident = input.ident;
    let Data::Struct(data) = input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "Model can only be derived for structs",
        ));
    };
    let Fields::Named(fields) = data.fields else {
        return Err(syn::Error::new_spanned(
            ident,
            "Model requires a struct with named fields",
        ));
    };

    let mut table = snake_case(&ident.to_string());
    let mut primary_key = None;
    let mut soft_delete = None;
    let mut version_field = None;
    let mut ignore_migration = false;
    let mut model_find_by = Vec::new();
    let mut model_find_json = Vec::new();
    let mut model_indexes = Vec::new();
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("orm"))
    {
        parse_model_attr(
            attr,
            &mut table,
            &mut model_find_by,
            &mut model_find_json,
            &mut model_indexes,
            &mut ignore_migration,
        )?;
    }

    let mut index_arguments = model_indexes;
    let mut metadata = Vec::new();
    let mut value_exprs = Vec::new();
    let mut row_fields = Vec::new();
    let mut sqlx_field_types = Vec::new();
    let mut field_proxies = Vec::new();
    let mut find_by_fields = HashMap::new();
    let mut field_find_by = Vec::new();
    let mut find_json_fields = HashMap::new();
    let mut field_column_names = HashSet::new();
    let mut generated_sources = Vec::new();
    let mut ignored_field_bounds = Vec::new();
    let mut rust_field_names = HashSet::new();
    let mut indexable_fields = HashMap::new();
    let mut row_field_index: usize = 0;
    let mut primary_key_value = quote!(None);
    let mut primary_key_is_none = quote!(false);
    let mut set_key = quote!({});
    let mut version_getter = quote!(None);
    let mut increment_version = quote!({});
    let mut initialize_version = quote!({});

    for field in fields.named {
        let field_ident = field.ident.expect("named field");
        let rust_name = field_ident.to_string();
        let mut column_name = rust_name.clone();
        let mut primary = false;
        let mut auto_increment = false;
        let mut unique = false;
        let mut soft = false;
        let mut version = false;
        let mut auto_create = false;
        let mut auto_update = false;
        let mut find_by = false;
        let mut index = false;
        let mut ignore = false;
        let mut has_non_ignore_attribute = false;
        let mut default = None;
        let mut generated_lowercase_of = None;
        let mut json_override = false;
        let mut postgres_type_override = None;
        let mut varchar_length = None;
        let mut text = false;
        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("orm"))
        {
            parse_field_attr(
                attr,
                &mut column_name,
                &mut primary,
                &mut auto_increment,
                &mut unique,
                &mut soft,
                &mut version,
                &mut auto_create,
                &mut auto_update,
                &mut find_by,
                &mut index,
                &mut ignore,
                &mut has_non_ignore_attribute,
                &mut default,
                &mut generated_lowercase_of,
                &mut json_override,
                &mut postgres_type_override,
                &mut varchar_length,
                &mut text,
            )?;
        }

        let normalized_rust_name = field_ident.unraw().to_string();
        rust_field_names.insert(normalized_rust_name.clone());
        if index {
            if unique {
                return Err(syn::Error::new_spanned(
                    &field_ident,
                    "`index` cannot be combined with `unique`; `unique` already creates an index",
                ));
            }
            index_arguments.push(IndexArguments {
                fields: vec![field_ident.clone()],
                unique: false,
            });
        }
        if ignore {
            if has_non_ignore_attribute {
                return Err(syn::Error::new_spanned(
                    &field.ty,
                    "`ignore` cannot be combined with other ORM field attributes",
                ));
            }
            let ignored_type = field.ty;
            ignored_field_bounds.push(quote!(#ignored_type: ::core::default::Default));
            row_fields.push(quote! {
                #field_ident: ::core::default::Default::default()
            });
            continue;
        }

        indexable_fields.insert(normalized_rust_name, column_name.clone());
        let (field_type, option_inner) = field_type(&field.ty, json_override)?;
        if (varchar_length.is_some() || text) && (field_type != "String" || option_inner.is_some())
        {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "`length` and `text` require a non-optional String field",
            ));
        }
        if varchar_length.is_some() && text {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "`length` cannot be combined with `text`",
            ));
        }
        if let Some(default) = &default {
            let valid = match default {
                DefaultSpec::Bool(_) => field_type == "Bool",
                DefaultSpec::Integer(_) => matches!(field_type.as_str(), "I16" | "I32" | "I64"),
                DefaultSpec::String(_) => field_type == "String",
                DefaultSpec::Json(_) => field_type == "Json",
                DefaultSpec::Uuid => field_type == "Uuid",
            };
            if !valid || option_inner.is_some() {
                return Err(syn::Error::new_spanned(
                    &field.ty,
                    "field default does not match the non-optional field type",
                ));
            }
        }
        if default.is_some() && (auto_create || auto_update) {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "explicit defaults cannot be combined with auto_create or auto_update",
            ));
        }
        if let Some(source) = &generated_lowercase_of {
            if field_type != "String" || option_inner.is_some() {
                return Err(syn::Error::new_spanned(
                    &field.ty,
                    "generated_lowercase_of requires a non-optional String field",
                ));
            }
            generated_sources.push(source.clone());
        }
        if generated_lowercase_of.is_some()
            && (default.is_some() || auto_create || auto_update || primary || auto_increment)
        {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "generated columns cannot have defaults, automatic timestamps, or primary keys",
            ));
        }
        field_column_names.insert(column_name.clone());
        sqlx_field_types.push(field.ty.clone());
        if let Some(inner) = &option_inner {
            sqlx_field_types.push(inner.clone());
        }
        find_json_fields.insert(
            field_ident.unraw().to_string(),
            (
                field_ident.clone(),
                column_name.clone(),
                field_type == "Json",
            ),
        );
        let inferred_postgres_type = postgres_field_type(&field.ty);
        if type_container(&field.ty).is_some()
            && inferred_postgres_type.is_none()
            && postgres_type_override.is_none()
        {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "unsupported PostgreSQL array or range element type",
            ));
        }
        let postgres_type = match (postgres_type_override, inferred_postgres_type) {
            (Some(database_type), _) => quote!(Some(#database_type)),
            (None, Some(database_type)) => quote!(Some(#database_type)),
            (None, None) => quote!(None),
        };
        let varchar_length = match varchar_length {
            Some(length) => quote!(Some(#length)),
            None => quote!(None),
        };
        let default_value = match default {
            Some(DefaultSpec::Bool(value)) => {
                quote!(Some(::afastorm::FieldDefault::Bool(#value)))
            }
            Some(DefaultSpec::Integer(value)) => {
                quote!(Some(::afastorm::FieldDefault::Integer(#value)))
            }
            Some(DefaultSpec::String(value)) => {
                quote!(Some(::afastorm::FieldDefault::String(#value)))
            }
            Some(DefaultSpec::Json(value)) => {
                quote!(Some(::afastorm::FieldDefault::Json(#value)))
            }
            Some(DefaultSpec::Uuid) => quote!(Some(::afastorm::FieldDefault::Uuid)),
            None => quote!(None),
        };
        let generated_lowercase = generated_lowercase_of
            .map(|source| quote!(Some(#source)))
            .unwrap_or_else(|| quote!(None));
        row_fields.push(quote! {
            #field_ident: <__AfastormDB as ::afastorm::OrmDatabase>::decode(row, #row_field_index)?
        });
        row_field_index += 1;
        let proxy_type = option_inner.clone().unwrap_or_else(|| field.ty.clone());
        field_proxies.push(quote! {
            #[allow(non_upper_case_globals)]
            pub const #field_ident: ::afastorm::ModelField<#proxy_type> =
                ::afastorm::ModelField::new(#column_name);
        });
        find_by_fields.insert(
            field_ident.unraw().to_string(),
            (field_ident.clone(), proxy_type.clone()),
        );
        if find_by {
            field_find_by.push(vec![(field_ident.clone(), proxy_type)]);
        }
        let nullable = option_inner.is_some();
        if primary && primary_key.replace(column_name.clone()).is_some() {
            return Err(syn::Error::new_spanned(
                field_ident,
                "a model may declare only one primary key",
            ));
        }
        if soft && soft_delete.replace(column_name.clone()).is_some() {
            return Err(syn::Error::new_spanned(
                field_ident,
                "a model may declare only one soft-delete field",
            ));
        }
        if version && version_field.replace(column_name.clone()).is_some() {
            return Err(syn::Error::new_spanned(
                field_ident,
                "a model may declare only one version field",
            ));
        }
        if soft && option_inner.is_none() {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "soft_delete fields must be Option<T>",
            ));
        }
        if (soft || auto_create || auto_update) && !supports_current_value(field_type.as_str()) {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "soft_delete, auto_create, and auto_update require a type that can store the database current time",
            ));
        }
        if version && (!matches!(field_type.as_str(), "I32" | "I64") || option_inner.is_some()) {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "version fields must be non-optional i32 or i64",
            ));
        }
        if (auto_create || auto_update) && (primary || auto_increment || soft || version) {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "auto_create and auto_update cannot be combined with primary_key, soft_delete, or version",
            ));
        }

        let field_type_token = match field_type.as_str() {
            "Bool" => quote!(::afastorm::FieldType::Bool),
            "I16" => quote!(::afastorm::FieldType::I16),
            "I32" => quote!(::afastorm::FieldType::I32),
            "I64" => quote!(::afastorm::FieldType::I64),
            "F32" => quote!(::afastorm::FieldType::F32),
            "F64" => quote!(::afastorm::FieldType::F64),
            "String" => quote!(::afastorm::FieldType::String),
            "Bytes" => quote!(::afastorm::FieldType::Bytes),
            "Json" => quote!(::afastorm::FieldType::Json),
            "Uuid" => quote!(::afastorm::FieldType::Uuid),
            "Date" => quote!(::afastorm::FieldType::Date),
            "Time" => quote!(::afastorm::FieldType::Time),
            "Timestamp" => quote!(::afastorm::FieldType::Timestamp),
            "TimestampTz" => quote!(::afastorm::FieldType::TimestampTz),
            "Numeric" => quote!(::afastorm::FieldType::Numeric),
            "BigNumeric" => quote!(::afastorm::FieldType::BigNumeric),
            "IpAddr" => quote!(::afastorm::FieldType::IpAddr),
            "IpNetwork" => quote!(::afastorm::FieldType::IpNetwork),
            "IpNet" => quote!(::afastorm::FieldType::IpNet),
            "MacAddress" => quote!(::afastorm::FieldType::MacAddress),
            "BitVec" => quote!(::afastorm::FieldType::BitVec),
            "PostgresArray" => quote!(::afastorm::FieldType::PostgresArray),
            "PostgresRange" => quote!(::afastorm::FieldType::PostgresRange),
            _ => unreachable!("field type is validated by field_type"),
        };
        let nullable = nullable && !auto_increment;
        metadata.push(quote! {
            ::afastorm::FieldInfo {
                rust_name: #rust_name,
                column_name: #column_name,
                field_type: #field_type_token,
                nullable: #nullable,
                primary_key: #primary,
                auto_increment: #auto_increment,
                unique: #unique,
                soft_delete: #soft,
                version: #version,
                auto_create: #auto_create,
                auto_update: #auto_update,
                default: #default_value,
                generated_lowercase_of: #generated_lowercase,
                postgres_type: #postgres_type,
                varchar_length: #varchar_length,
                text: #text,
            }
        });

        let value_expr = quote! {
            (#rust_name, ::afastorm::BindValue::new(self.#field_ident.clone()))
        };
        value_exprs.push(value_expr);

        if primary {
            primary_key_value = if option_inner.is_some() {
                primary_key_is_none = quote!(self.#field_ident.is_none());
                quote! {
                    self.#field_ident.as_ref().map(|value| {
                        ::afastorm::BindValue::new(value.clone())
                    })
                }
            } else {
                quote! {
                    Some(::afastorm::BindValue::new(self.#field_ident.clone()))
                }
            };
            if auto_increment {
                set_key = quote! {
                    if let Ok(value) = i64::try_from(id) {
                        self.#field_ident = Some(value);
                    }
                };
            }
        }
        if version {
            version_getter = if field_type == "I32" {
                quote!(Some(i64::from(self.#field_ident)))
            } else {
                quote!(Some(self.#field_ident))
            };
            increment_version = quote! {
                self.#field_ident = self.#field_ident.saturating_add(1);
            };
            initialize_version = quote! {
                self.#field_ident = 1;
            };
        }
    }

    for source in generated_sources {
        if !field_column_names.contains(&source) {
            return Err(syn::Error::new(
                ident.span(),
                format!("generated column source `{source}` is not a model column"),
            ));
        }
    }

    let primary_key = primary_key
        .map(|column| quote!(Some(#column)))
        .unwrap_or_else(|| quote!(None));
    let soft_delete = soft_delete
        .map(|column| quote!(Some(#column)))
        .unwrap_or_else(|| quote!(None));
    let version = version_field
        .map(|column| quote!(Some(#column)))
        .unwrap_or_else(|| quote!(None));
    let sqlx_field_bounds = sqlx_field_types
        .iter()
        .map(|field_type| {
            quote! {
            #field_type: Clone + Send + Sync + 'static
                + ::afastorm::sqlx::Type<__AfastormDB>
                + for<'__q> ::afastorm::sqlx::Encode<'__q, __AfastormDB>
                + for<'__r> ::afastorm::sqlx::Decode<'__r, __AfastormDB>
            }
        })
        .collect::<Vec<_>>();

    let mut find_by_specs = field_find_by;
    for fields in model_find_by {
        let mut spec = Vec::with_capacity(fields.len());
        for field in fields {
            let field_name = field.unraw().to_string();
            let Some((field_ident, field_type)) = find_by_fields.get(&field_name) else {
                return Err(syn::Error::new_spanned(
                    field,
                    format!("find_by references unknown model field `{field_name}`"),
                ));
            };
            spec.push((field_ident.clone(), field_type.clone()));
        }
        find_by_specs.push(spec);
    }

    let mut generated_find_by_names = HashSet::new();
    let mut find_by_trait_methods = Vec::with_capacity(find_by_specs.len());
    let mut find_by_impl_methods = Vec::with_capacity(find_by_specs.len());
    let find_by_trait = format_ident!("{}FindBy", ident);
    for spec in find_by_specs {
        let field_names = spec
            .iter()
            .map(|(field, _)| field.unraw().to_string())
            .collect::<Vec<_>>();
        let method_name = format!("find_by_{}", field_names.join("_"));
        if !generated_find_by_names.insert(method_name.clone()) {
            return Err(syn::Error::new_spanned(
                &ident,
                format!("duplicate generated method `{method_name}`"),
            ));
        }
        let method_ident = format_ident!("{method_name}");
        let arguments = spec
            .iter()
            .enumerate()
            .map(|(index, (_, ty))| {
                let argument = format_ident!("find_by_value_{index}");
                quote!(#argument: #ty)
            })
            .collect::<Vec<_>>();
        let conditions = spec.iter().enumerate().map(|(index, (field, _))| {
            let argument = format_ident!("find_by_value_{index}");
            quote!(#ident::#field.eq(#argument))
        });
        let mut conditions = conditions;
        let Some(first_condition) = conditions.next() else {
            return Err(syn::Error::new_spanned(
                &ident,
                "find_by requires at least one field",
            ));
        };
        let condition = conditions.fold(first_condition, |left, right| quote!(#left.and(#right)));
        find_by_trait_methods.push(quote! {
            async fn #method_ident(
                &self,
                #(#arguments),*
            ) -> ::afastorm::Result<Option<#ident>>;
        });
        find_by_impl_methods.push(quote! {
            async fn #method_ident(
                &self,
                #(#arguments),*
            ) -> ::afastorm::Result<Option<#ident>> {
                self.first_where(#condition).await
            }
        });
    }

    let mut model_index_names = HashSet::new();
    let index_metadata = index_arguments
        .iter()
        .map(|index| {
            if index.fields.is_empty() {
                return Err(syn::Error::new(
                    ident.span(),
                    "index requires at least one field",
                ));
            }
            let mut field_names = HashSet::new();
            let columns = index
                .fields
                .iter()
                .map(|field| {
                    let name = field.unraw().to_string();
                    if !rust_field_names.contains(&name) {
                        return Err(syn::Error::new_spanned(
                            field,
                            "index fields must name fields on the struct",
                        ));
                    }
                    let Some(column) = indexable_fields.get(&name) else {
                        return Err(syn::Error::new_spanned(
                            field,
                            "index cannot reference an ignored field",
                        ));
                    };
                    if !field_names.insert(name) {
                        return Err(syn::Error::new_spanned(
                            field,
                            "an index cannot list the same field more than once",
                        ));
                    }
                    Ok(column.clone())
                })
                .collect::<syn::Result<Vec<_>>>()?;
            let prefix = if index.unique { "uq" } else { "idx" };
            let name = format!("{prefix}_{}_{}", table, columns.join("_"));
            if !model_index_names.insert(name.clone()) {
                return Err(syn::Error::new_spanned(
                    &index.fields[0],
                    "duplicate model index declaration",
                ));
            }
            let unique = index.unique;
            Ok(quote! {
                ::afastorm::ModelIndexInfo {
                    name: #name,
                    columns: &[#(#columns),*],
                    unique: #unique,
                }
            })
        })
        .collect::<syn::Result<Vec<_>>>()?;
    let find_by_items = if find_by_trait_methods.is_empty() {
        quote! {}
    } else {
        quote! {
            #visibility trait #find_by_trait {
                #(#find_by_trait_methods)*
            }

            impl<__AfastormDB: ::afastorm::OrmDatabase>
                #find_by_trait for ::afastorm::Repository<#ident, __AfastormDB>
            where
                <__AfastormDB as ::afastorm::OrmDatabase>::SqlxArguments:
                    ::afastorm::sqlx::Arguments<Database = __AfastormDB>
                    + ::afastorm::sqlx::IntoArguments<__AfastormDB>,
                for<'__c> &'__c mut <__AfastormDB as ::afastorm::Database>::Connection:
                    ::afastorm::sqlx::Executor<'__c, Database = __AfastormDB>,
                #(#sqlx_field_bounds,)*
                #(#ignored_field_bounds,)*
                #ident: ::afastorm::Model<__AfastormDB>,
            {
                #(#find_by_impl_methods)*
            }
        }
    };

    let mut find_json_trait_methods = Vec::new();
    let mut find_json_impl_methods = Vec::new();
    let find_json_trait = format_ident!("{}FindJson", ident);
    let mut generated_find_json_names = HashSet::new();
    for find_json in model_find_json {
        let segments = find_json
            .path
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let Some((_, column_name, is_json)) = segments
            .first()
            .and_then(|field| find_json_fields.get(*field))
        else {
            return Err(syn::Error::new(
                ident.span(),
                format!("find_json references unknown model field `{}`", segments[0]),
            ));
        };
        if !is_json {
            return Err(syn::Error::new(
                ident.span(),
                format!(
                    "find_json field `{}` must be serde_json::Value or Option<serde_json::Value>",
                    segments[0]
                ),
            ));
        }
        let path_idents = segments[1..]
            .iter()
            .map(|segment| LitStr::new(segment, ident.span()))
            .collect::<Vec<_>>();
        let name_parts = segments
            .iter()
            .map(|segment| snake_case(segment))
            .collect::<Vec<_>>()
            .join("_");
        for operation in find_json.operations {
            let (suffix, arg_type, value_expr) = match operation {
                FindJsonOperation::Eq => {
                    ("eq", quote!(::serde_json::Value), quote!(find_json_value))
                }
                FindJsonOperation::Ne => {
                    ("ne", quote!(::serde_json::Value), quote!(find_json_value))
                }
                FindJsonOperation::Contains => (
                    "contains",
                    quote!(::serde_json::Value),
                    quote!(find_json_value),
                ),
                FindJsonOperation::HasKey => (
                    "has_key",
                    quote!(String),
                    quote!(::serde_json::Value::String(find_json_value)),
                ),
                FindJsonOperation::HasAnyKeys | FindJsonOperation::HasAllKeys => {
                    let json_value = quote! {
                        ::serde_json::Value::Array(
                            find_json_value
                                .into_iter()
                                .map(::serde_json::Value::String)
                                .collect()
                        )
                    };
                    (
                        if operation == FindJsonOperation::HasAnyKeys {
                            "has_any_keys"
                        } else {
                            "has_all_keys"
                        },
                        quote!(Vec<String>),
                        quote!(#json_value),
                    )
                }
                FindJsonOperation::Gt
                | FindJsonOperation::Gte
                | FindJsonOperation::Lt
                | FindJsonOperation::Lte => {
                    let suffix = match operation {
                        FindJsonOperation::Gt => "gt",
                        FindJsonOperation::Gte => "gte",
                        FindJsonOperation::Lt => "lt",
                        _ => "lte",
                    };
                    (
                        suffix,
                        quote!(::serde_json::Number),
                        quote!(::serde_json::Value::Number(find_json_value)),
                    )
                }
                FindJsonOperation::Like
                | FindJsonOperation::StartsWith
                | FindJsonOperation::EndsWith
                | FindJsonOperation::StringContains => {
                    let suffix = match operation {
                        FindJsonOperation::Like => "like",
                        FindJsonOperation::StartsWith => "starts_with",
                        FindJsonOperation::EndsWith => "ends_with",
                        _ => "string_contains",
                    };
                    (
                        suffix,
                        quote!(String),
                        quote!(::serde_json::Value::String(find_json_value)),
                    )
                }
            };
            let method_name = format!("find_json_{suffix}_{name_parts}");
            if !generated_find_json_names.insert(method_name.clone()) {
                return Err(syn::Error::new(
                    ident.span(),
                    format!("duplicate generated method `{method_name}`"),
                ));
            }
            let method_ident = format_ident!("{method_name}");
            let column_name = LitStr::new(column_name, ident.span());
            let operator = match operation {
                FindJsonOperation::Eq => quote!(::afastorm::JsonOperator::Eq),
                FindJsonOperation::Ne => quote!(::afastorm::JsonOperator::Ne),
                FindJsonOperation::Contains => quote!(::afastorm::JsonOperator::Contains),
                FindJsonOperation::HasKey => quote!(::afastorm::JsonOperator::HasKey),
                FindJsonOperation::HasAnyKeys => quote!(::afastorm::JsonOperator::HasAnyKeys),
                FindJsonOperation::HasAllKeys => quote!(::afastorm::JsonOperator::HasAllKeys),
                FindJsonOperation::Gt => quote!(::afastorm::JsonOperator::Gt),
                FindJsonOperation::Gte => quote!(::afastorm::JsonOperator::Gte),
                FindJsonOperation::Lt => quote!(::afastorm::JsonOperator::Lt),
                FindJsonOperation::Lte => quote!(::afastorm::JsonOperator::Lte),
                FindJsonOperation::Like => quote!(::afastorm::JsonOperator::Like),
                FindJsonOperation::StartsWith => quote!(::afastorm::JsonOperator::StartsWith),
                FindJsonOperation::EndsWith => quote!(::afastorm::JsonOperator::EndsWith),
                FindJsonOperation::StringContains => {
                    quote!(::afastorm::JsonOperator::StringContains)
                }
            };
            let condition = quote! {
                ::afastorm::Condition::json_lookup(
                    ::afastorm::Field::new(#column_name),
                    &[#(#path_idents),*],
                    #operator,
                    #value_expr,
                )
            };
            let method = quote! {
                async fn #method_ident(
                    &self,
                    find_json_value: #arg_type,
                ) -> ::afastorm::Result<Option<#ident>> {
                    self.first_where(#condition).await
                }
            };
            find_json_trait_methods.push(quote! {
                async fn #method_ident(
                    &self,
                    find_json_value: #arg_type,
                ) -> ::afastorm::Result<Option<#ident>>;
            });
            find_json_impl_methods.push(method);
        }
    }
    let find_json_items = if find_json_trait_methods.is_empty() {
        quote! {}
    } else {
        quote! {
            #visibility trait #find_json_trait {
                #(#find_json_trait_methods)*
            }

            impl<__AfastormDB: ::afastorm::OrmDatabase>
                #find_json_trait for ::afastorm::Repository<#ident, __AfastormDB>
            where
                <__AfastormDB as ::afastorm::OrmDatabase>::SqlxArguments:
                    ::afastorm::sqlx::Arguments<Database = __AfastormDB>
                    + ::afastorm::sqlx::IntoArguments<__AfastormDB>,
                for<'__c> &'__c mut <__AfastormDB as ::afastorm::Database>::Connection:
                    ::afastorm::sqlx::Executor<'__c, Database = __AfastormDB>,
                #(#sqlx_field_bounds,)*
                #(#ignored_field_bounds,)*
                #ident: ::afastorm::Model<__AfastormDB>,
            {
                #(#find_json_impl_methods)*
            }
        }
    };

    let expanded = quote! {
        impl ::afastorm::ModelMetadata for #ident {
            const INFO: ::afastorm::ModelInfo = ::afastorm::ModelInfo {
                rust_name: stringify!(#ident),
                table_name: #table,
                fields: &[#(#metadata),*],
                primary_key: #primary_key,
                soft_delete_field: #soft_delete,
                version_field: #version,
                ignore_migration: #ignore_migration,
            };
            const INDEXES: &'static [::afastorm::ModelIndexInfo] = &[#(#index_metadata),*];
        }

        impl<__AfastormDB: ::afastorm::OrmDatabase> ::afastorm::Model<__AfastormDB> for #ident
        where
            #(#sqlx_field_bounds,)*
            #(#ignored_field_bounds,)*
        {
            fn from_orm_row(row: &<__AfastormDB as ::afastorm::Database>::Row) -> ::afastorm::Result<Self> {
                Ok(Self {
                    #(#row_fields),*
                })
            }

            fn values(&self) -> Vec<(&'static str, ::afastorm::BindValue<__AfastormDB>)> {
                vec![#(#value_exprs),*]
            }

            fn primary_key_value(&self) -> Option<::afastorm::BindValue<__AfastormDB>> {
                #primary_key_value
            }

            fn primary_key_is_none(&self) -> bool {
                #primary_key_is_none
            }
            fn set_generated_primary_key(&mut self, id: i64) {
                #set_key
            }

            fn version_value(&self) -> Option<i64> {
                #version_getter
            }

            fn increment_version(&mut self) {
                #increment_version
            }

            fn initialize(&mut self) {
                #initialize_version
            }
        }

        impl #ident {
            pub const INFO: ::afastorm::ModelInfo = ::afastorm::ModelInfo {
                rust_name: stringify!(#ident),
                table_name: #table,
                fields: &[#(#metadata),*],
                primary_key: #primary_key,
                soft_delete_field: #soft_delete,
                version_field: #version,
                ignore_migration: #ignore_migration,
            };

            #(#field_proxies)*
        }

        #find_by_items
        #find_json_items
    };
    Ok(expanded)
}

#[allow(clippy::too_many_arguments)]
fn parse_model_attr(
    attr: &Attribute,
    table: &mut String,
    find_by: &mut Vec<Vec<syn::Ident>>,
    find_json: &mut Vec<FindJsonArguments>,
    indexes: &mut Vec<IndexArguments>,
    ignore_migration: &mut bool,
) -> syn::Result<()> {
    let mut last_index = None;
    attr.parse_nested_meta(|meta| {
        if !meta.path.is_ident("index") && !meta.path.is_ident("unique") {
            last_index = None;
        }
        if meta.path.is_ident("table") {
            let value = meta.value()?.parse::<LitStr>()?.value();
            validate_identifier(&value, meta.path.span(), "table")?;
            *table = value;
        } else if meta.path.is_ident("index") {
            let mut fields = Vec::new();
            meta.parse_nested_meta(|nested| {
                let Some(field) = nested.path.get_ident() else {
                    return Err(nested.error("index fields must be identifiers"));
                };
                reject_option_value(&nested, "index field")?;
                fields.push(field.clone());
                Ok(())
            })?;
            if fields.is_empty() {
                return Err(meta.error("index requires at least one field"));
            }
            indexes.push(IndexArguments {
                fields,
                unique: false,
            });
            last_index = Some(indexes.len() - 1);
        } else if meta.path.is_ident("unique") {
            reject_option_value(&meta, "unique")?;
            let Some(index) = last_index.take() else {
                return Err(meta.error("model-level `unique` must follow an `index(...)`"));
            };
            indexes[index].unique = true;
        } else if meta.path.is_ident("find_by") {
            let mut fields = Vec::new();
            meta.parse_nested_meta(|nested| {
                let Some(field) = nested.path.get_ident() else {
                    return Err(nested.error("find_by fields must be identifiers"));
                };
                fields.push(field.clone());
                Ok(())
            })?;
            if fields.is_empty() {
                return Err(meta.error("find_by requires at least one field"));
            }
            find_by.push(fields);
        } else if meta.path.is_ident("find_json") {
            find_json.push(meta.input.parse::<FindJsonArguments>()?);
        } else if meta.path.is_ident("ignore_migration") {
            reject_option_value(&meta, "ignore_migration")?;
            *ignore_migration = true;
        } else {
            return Err(meta.error("unsupported model attribute"));
        }
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
fn parse_field_attr(
    attr: &Attribute,
    column: &mut String,
    primary: &mut bool,
    auto_increment: &mut bool,
    unique: &mut bool,
    soft_delete: &mut bool,
    version: &mut bool,
    auto_create: &mut bool,
    auto_update: &mut bool,
    find_by: &mut bool,
    index: &mut bool,
    ignore: &mut bool,
    has_non_ignore_attribute: &mut bool,
    default: &mut Option<DefaultSpec>,
    generated_lowercase_of: &mut Option<String>,
    json_override: &mut bool,
    postgres_type: &mut Option<String>,
    varchar_length: &mut Option<u16>,
    text: &mut bool,
) -> syn::Result<()> {
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("ignore") {
            reject_option_value(&meta, "ignore")?;
            *ignore = true;
        } else if meta.path.is_ident("column") {
            *has_non_ignore_attribute = true;
            let value = meta.value()?.parse::<LitStr>()?.value();
            validate_identifier(&value, meta.path.span(), "column")?;
            *column = value;
        } else if meta.path.is_ident("primary_key") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "primary_key")?;
            *primary = true;
        } else if meta.path.is_ident("auto_increment") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "auto_increment")?;
            *auto_increment = true;
        } else if meta.path.is_ident("unique") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "unique")?;
            *unique = true;
        } else if meta.path.is_ident("length") {
            *has_non_ignore_attribute = true;
            let value = meta
                .value()?
                .parse::<syn::LitInt>()?
                .base10_parse::<u16>()?;
            if value == 0 {
                return Err(meta.error("`length` must be at least 1"));
            }
            if value > 16383 {
                return Err(meta.error("`length` must not exceed 16383"));
            }
            *varchar_length = Some(value);
        } else if meta.path.is_ident("text") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "text")?;
            *text = true;
        } else if meta.path.is_ident("soft_delete") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "soft_delete")?;
            *soft_delete = true;
        } else if meta.path.is_ident("version") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "version")?;
            *version = true;
        } else if meta.path.is_ident("auto_create") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "auto_create")?;
            *auto_create = true;
        } else if meta.path.is_ident("auto_update") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "auto_update")?;
            *auto_update = true;
        } else if meta.path.is_ident("find_by") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "find_by")?;
            *find_by = true;
        } else if meta.path.is_ident("index") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "index")?;
            *index = true;
        } else if meta.path.is_ident("default_bool") {
            *has_non_ignore_attribute = true;
            set_default(
                attr,
                default,
                DefaultSpec::Bool(meta.value()?.parse::<syn::LitBool>()?.value),
            )?;
        } else if meta.path.is_ident("default_int") {
            *has_non_ignore_attribute = true;
            let value = meta
                .value()?
                .parse::<syn::LitInt>()?
                .base10_parse::<i64>()?;
            set_default(attr, default, DefaultSpec::Integer(value))?;
        } else if meta.path.is_ident("default_string") {
            *has_non_ignore_attribute = true;
            let value = meta.value()?.parse::<LitStr>()?.value();
            set_default(attr, default, DefaultSpec::String(value))?;
        } else if meta.path.is_ident("default_json") {
            *has_non_ignore_attribute = true;
            let value = meta.value()?.parse::<LitStr>()?.value();
            set_default(attr, default, DefaultSpec::Json(value))?;
        } else if meta.path.is_ident("default_uuid") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "default_uuid")?;
            set_default(attr, default, DefaultSpec::Uuid)?;
        } else if meta.path.is_ident("generated_lowercase_of") {
            *has_non_ignore_attribute = true;
            let source = meta.value()?.parse::<LitStr>()?.value();
            validate_identifier(&source, meta.path.span(), "generated source column")?;
            *generated_lowercase_of = Some(source);
        } else if meta.path.is_ident("json") {
            *has_non_ignore_attribute = true;
            reject_option_value(&meta, "json")?;
            *json_override = true;
        } else if meta.path.is_ident("find_json") {
            return Err(meta.error("find_json is only supported as a model-level attribute"));
        } else if meta.path.is_ident("postgres_type") {
            *has_non_ignore_attribute = true;
            let value = meta.value()?.parse::<LitStr>()?.value();
            *postgres_type = Some(value);
        } else {
            return Err(meta.error("unsupported field attribute"));
        }
        Ok(())
    })?;
    if *auto_increment && !*primary {
        return Err(syn::Error::new_spanned(
            attr,
            "auto_increment requires primary_key",
        ));
    }
    Ok(())
}

fn set_default(
    attr: &Attribute,
    default: &mut Option<DefaultSpec>,
    value: DefaultSpec,
) -> syn::Result<()> {
    if default.replace(value).is_some() {
        return Err(syn::Error::new_spanned(
            attr,
            "a field may declare only one default",
        ));
    }
    Ok(())
}

fn reject_option_value(meta: &syn::meta::ParseNestedMeta<'_>, name: &str) -> syn::Result<()> {
    if meta.input.peek(Token![=]) || meta.input.peek(syn::token::Paren) {
        return Err(meta.error(format!("`{name}` does not accept a value")));
    }
    Ok(())
}

fn validate_identifier(value: &str, span: proc_macro2::Span, name: &str) -> syn::Result<()> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(syn::Error::new(
            span,
            format!("`{name}` must contain only ASCII letters, digits, or underscores"),
        ));
    }
    Ok(())
}

fn field_type(ty: &Type, json_override: bool) -> syn::Result<(String, Option<Type>)> {
    let (inner, optional) = if let Type::Path(path) = ty {
        let segment = path
            .path
            .segments
            .last()
            .ok_or_else(|| syn::Error::new_spanned(ty, "unsupported model field type"))?;
        if segment.ident == "Option" {
            let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
                return Err(syn::Error::new_spanned(ty, "Option requires a type"));
            };
            let Some(syn::GenericArgument::Type(inner)) = arguments.args.first() else {
                return Err(syn::Error::new_spanned(ty, "Option requires a type"));
            };
            (inner, Some(inner.clone()))
        } else {
            (ty, None)
        }
    } else {
        return Err(syn::Error::new_spanned(ty, "unsupported model field type"));
    };
    if json_override {
        if type_container(ty).is_some() {
            return Err(syn::Error::new_spanned(
                ty,
                "json cannot be combined with PostgreSQL array or range fields",
            ));
        }
        return Ok(("Json".to_owned(), optional));
    }
    let (name, is_json_value) = match inner {
        Type::Path(path) => (
            path.path.segments.last().unwrap().ident.to_string(),
            path.path.segments.len() > 1
                && path.path.segments[path.path.segments.len() - 2].ident == "serde_json",
        ),
        _ => {
            return Err(syn::Error::new_spanned(
                inner,
                "unsupported model field type",
            ));
        }
    };
    let container = type_container(ty);
    let kind = match container.as_deref() {
        Some("PgArray" | "Vec") => "PostgresArray",
        Some("PgRange") => "PostgresRange",
        _ => match name.as_str() {
            "bool" => "Bool",
            "i16" => "I16",
            "i32" => "I32",
            "i64" => "I64",
            "f32" => "F32",
            "f64" => "F64",
            "Vec" if is_bytes(inner) => "Bytes",
            "String" | "str" => "String",
            "Value" if is_json_value => "Json",
            "Uuid" => "Uuid",
            "NaiveDate" | "Date" => "Date",
            "NaiveTime" | "Time" => "Time",
            "NaiveDateTime" | "PrimitiveDateTime" => "Timestamp",
            "DateTime" | "OffsetDateTime" => "TimestampTz",
            "Decimal" if is_crate_type(inner, "rust_decimal") => "Numeric",
            "BigDecimal" => "BigNumeric",
            "IpAddr" => "IpAddr",
            "IpNetwork" => "IpNetwork",
            "IpNet" => "IpNet",
            "MacAddress" => "MacAddress",
            "BitVec" => "BitVec",
            _ => {
                return Err(syn::Error::new_spanned(
                    inner,
                    "unsupported model field type; enable the corresponding afastorm feature for SQLx types",
                ));
            }
        },
    };
    Ok((kind.to_owned(), optional))
}

fn type_container(ty: &Type) -> Option<String> {
    let Type::Path(path) = ty else {
        return None;
    };
    let segment = path.path.segments.last()?;
    if segment.ident == "Option" {
        let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return None;
        };
        let Some(syn::GenericArgument::Type(inner)) = arguments.args.first() else {
            return None;
        };
        return type_container(inner);
    }
    if segment.ident == "Vec" && !is_bytes(ty) {
        return Some("Vec".to_owned());
    }
    matches!(segment.ident.to_string().as_str(), "PgArray" | "PgRange")
        .then(|| segment.ident.to_string())
}

fn postgres_field_type(ty: &Type) -> Option<String> {
    let Type::Path(path) = ty else {
        return None;
    };
    let mut segment = path.path.segments.last()?;
    if segment.ident == "Option" {
        let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return None;
        };
        let Some(syn::GenericArgument::Type(inner)) = arguments.args.first() else {
            return None;
        };
        return postgres_field_type(inner);
    }
    let is_array = segment.ident == "PgArray" || segment.ident == "Vec" && !is_bytes(ty);
    let is_range = segment.ident == "PgRange";
    if !is_array && !is_range {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    let Some(syn::GenericArgument::Type(mut inner)) = arguments.args.first().cloned() else {
        return None;
    };
    if let Type::Path(path) = &inner
        && path.path.segments.last()?.ident == "Option"
    {
        let syn::PathArguments::AngleBracketed(arguments) = &path.path.segments.last()?.arguments
        else {
            return None;
        };
        let Some(syn::GenericArgument::Type(unwrapped)) = arguments.args.first() else {
            return None;
        };
        inner = unwrapped.clone();
    }
    let Type::Path(inner_path) = inner else {
        return None;
    };
    segment = inner_path.path.segments.last()?;
    let rust_type = segment.ident.to_string();
    let pg_type = match rust_type.as_str() {
        "bool" => "BOOL",
        "i8" => "\"CHAR\"",
        "i16" => "INT2",
        "i32" => "INT4",
        "i64" => "INT8",
        "f32" => "FLOAT4",
        "f64" => "FLOAT8",
        "String" | "str" => "TEXT",
        "Value" => "JSONB",
        "PgInterval" => "INTERVAL",
        "Uuid" => "UUID",
        "NaiveDate" | "Date" => "DATE",
        "NaiveTime" | "Time" => "TIME",
        "NaiveDateTime" | "PrimitiveDateTime" => "TIMESTAMP",
        "DateTime" | "OffsetDateTime" => "TIMESTAMPTZ",
        "Decimal" | "BigDecimal" => "NUMERIC",
        "IpAddr" | "IpNetwork" | "IpNet" => "INET",
        "MacAddress" => "MACADDR",
        "BitVec" => "BIT VARYING",
        _ => return None,
    };
    if is_array {
        Some(format!("{pg_type}[]"))
    } else {
        Some(
            match pg_type {
                "INT4" => "INT4RANGE",
                "INT8" => "INT8RANGE",
                "DATE" => "DATERANGE",
                "TIMESTAMP" => "TSRANGE",
                "TIMESTAMPTZ" => "TSTZRANGE",
                "NUMERIC" => "NUMRANGE",
                _ => return None,
            }
            .to_owned(),
        )
    }
}

fn is_bytes(ty: &Type) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };
    if segment.ident != "Vec" {
        return false;
    }
    matches!(
        &segment.arguments,
        syn::PathArguments::AngleBracketed(arguments)
            if matches!(arguments.args.first(), Some(syn::GenericArgument::Type(Type::Path(inner)))
                if inner.path.is_ident("u8"))
    )
}

fn is_crate_type(ty: &Type, crate_name: &str) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };
    path.path.segments.len() > 1
        && path.path.segments[path.path.segments.len() - 2].ident == crate_name
}

fn supports_current_value(field_type: &str) -> bool {
    matches!(
        field_type,
        "Bool"
            | "I32"
            | "I64"
            | "F32"
            | "F64"
            | "String"
            | "Json"
            | "Date"
            | "Time"
            | "Timestamp"
            | "TimestampTz"
            | "Numeric"
            | "BigNumeric"
    )
}

fn snake_case(name: &str) -> String {
    let chars = name.chars().collect::<Vec<_>>();
    let mut output = String::with_capacity(name.len());
    for (index, ch) in chars.iter().copied().enumerate() {
        let previous = index
            .checked_sub(1)
            .and_then(|previous| chars.get(previous));
        let next = chars.get(index + 1);
        if ch.is_ascii_uppercase()
            && index > 0
            && (previous
                .is_some_and(|previous| previous.is_ascii_lowercase() || previous.is_ascii_digit())
                || (previous.is_some_and(|previous| previous.is_ascii_uppercase())
                    && next.is_some_and(|next| next.is_ascii_lowercase())))
        {
            output.push('_');
        }
        output.push(ch.to_ascii_lowercase());
    }
    output
}
