//LICENSE Portions Copyright 2026 PgCentral Foundation, Inc. <contact@pgcentral.org>
//LICENSE
//LICENSE Use of this source code is governed by the MIT license that can be found in the LICENSE file.

//! Compile the generated integer bridges against independently inspected C typedefs.
#![cfg(all(
    target_pointer_width = "64",
    target_endian = "little",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    any(target_os = "linux", target_os = "macos"),
))]

#[path = "support/rust_oracle.rs"]
mod rust_oracle;

use pgrx_c_macros::{
    AnalysisSession, BindingCatalog, MacroScanner, emit_support_artifact_with_bindings, inspect,
    pg_sys_integer_bridges, support_rust_cfg,
};
use std::path::PathBuf;

#[test]
fn transaction_ids_preserve_all_bits_and_reject_the_wrong_feature() {
    let scanner = MacroScanner::new().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let header = directory.path().join("transaction_id.h");
    let support = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../pgrx-pg-sys/src/c_macros/support.rs")
        .canonicalize()
        .unwrap();
    for (c_type, rust_type, wide) in [
        ("unsigned int", "u32", false),
        ("unsigned long", "u64", true),
        ("unsigned long long", "u64", true),
    ] {
        std::fs::write(
            &header,
            format!("typedef unsigned int Oid;\ntypedef {c_type} TransactionId;\ntypedef TransactionId MultiXactId;\n"),
        )
        .unwrap();
        let frontend = inspect(&scanner, &header, &["-std=c11".into()], None).unwrap();
        let session = AnalysisSession::prepare(&scanner, &frontend, &[] as &[&str]).unwrap();
        let runtime = emit_support_artifact_with_bindings(
            &session,
            &[] as &[&str],
            &BindingCatalog::default(),
        )
        .unwrap();
        let runtime = runtime.rust;
        let bridges = pg_sys_integer_bridges(&frontend).unwrap();
        let source = format!(
            r#"
#[path = {support:?}] pub mod __pgrx_c_macros;
#[derive(Clone, Copy)] pub struct Oid(u32);
impl Oid {{ pub fn to_u32(self) -> u32 {{ self.0 }} pub fn from_u32(v: u32) -> Self {{ Self(v) }} }}
#[derive(Clone, Copy)] pub struct TransactionId({rust_type});
impl TransactionId {{
    pub fn into_inner(self) -> {rust_type} {{ self.0 }}
    pub fn from_inner(v: {rust_type}) -> Self {{ Self(v) }}
}}
{runtime}
{bridges}
fn main() {{
    use __pgrx_c_macros::{{IntoCValue, expression::IntegerStorage}};
    for value in [0, 3, {rust_type}::MAX / 2 + 1, {rust_type}::MAX] {{
        let xid = TransactionId::from_inner(value);
        assert_eq!(xid.into_c_value().get(), value);
        assert_eq!(TransactionId::encode(xid.decode()).into_inner(), value);
    }}
}}
"#
        );
        let mut cfg = support_rust_cfg(frontend.profile()).unwrap();
        if wide {
            cfg.push("feature=\"xid8\"".into());
        }
        rust_oracle::run_rust_with_cfg(&source, &cfg);
        if wide {
            cfg.pop();
        } else {
            cfg.push("feature=\"xid8\"".into());
        }
        let error = rust_oracle::reject_rust_with_cfg(&source, &cfg);
        assert!(error.contains("xid8 must match the TransactionId width"));
        if wide {
            std::fs::write(&header, format!("typedef unsigned int Oid;\ntypedef {c_type} TransactionId;\ntypedef unsigned int MultiXactId;\n")).unwrap();
            let frontend = inspect(&scanner, &header, &["-std=c11".into()], None).unwrap();
            assert!(matches!(
                pg_sys_integer_bridges(&frontend),
                Err(pgrx_c_macros::SupportProfileError::PgSysIntegerType {
                    name: "MultiXactId",
                    ..
                })
            ));
        }
    }
}
