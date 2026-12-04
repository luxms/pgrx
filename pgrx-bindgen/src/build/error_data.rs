//LICENSE Portions Copyright 2026 PgCentral Foundation, Inc. <contact@pgcentral.org>
//LICENSE
//LICENSE Use of this source code is governed by the MIT license that can be found in the LICENSE file.

//! Detect Astra's audit string in the actual selected ErrorData declaration.

/// Only the ErrorData field selects this configuration, not a server version or host OS.
/// The runtime's typed copy and exhaustive construction still check its representation
/// and reject any other unhandled vendor fields.
pub(super) fn has_pgac_context(bindings: &syn::File) -> bool {
    bindings.items.iter().any(|item| {
        let syn::Item::Struct(item) = item else { return false };
        item.ident == "ErrorData"
            && item
                .fields
                .iter()
                .any(|field| field.ident.as_ref().is_some_and(|name| name == "pgac_context"))
    })
}
