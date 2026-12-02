//LICENSE Portions Copyright 2019-2021 ZomboDB, LLC.
//LICENSE
//LICENSE Portions Copyright 2021-2023 Technology Concepts & Design, Inc.
//LICENSE
//LICENSE Portions Copyright 2023-2023 PgCentral Foundation, Inc. <contact@pgcentral.org>
//LICENSE
//LICENSE All rights reserved.
//LICENSE
//LICENSE Use of this source code is governed by the MIT license that can be found in the LICENSE file.
use crate::__pgrx_c_macros::{CUnsignedInt, CValue, expression_result::CExpression};
use pgrx_sql_entity_graph::metadata::{
    ArgumentError, ReturnsError, ReturnsRef, SqlMappingRef, SqlTranslatable, TypeOrigin,
};
use std::fmt::{self, Debug, Display, Formatter};

pub type MultiXactId = TransactionId;

#[cfg(feature = "xid8")]
type InternalTransactionId = u64;

#[cfg(not(feature = "xid8"))]
type InternalTransactionId = u32;

/// An `xid` type from PostgreSQL
#[repr(transparent)]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(serde::Deserialize, serde::Serialize)]
pub struct TransactionId(InternalTransactionId);

impl TransactionId {
    /// Invalid transaction identity from the selected PostgreSQL headers.
    pub const INVALID: Self =
        Self::from_header_constant(crate::include::InvalidTransactionId as u128);
    /// Bootstrap transaction identity from the selected PostgreSQL headers.
    pub const BOOTSTRAP: Self =
        Self::from_header_constant(crate::include::BootstrapTransactionId as u128);
    /// Frozen transaction identity from the selected PostgreSQL headers.
    pub const FROZEN: Self =
        Self::from_header_constant(crate::include::FrozenTransactionId as u128);
    /// First normal transaction identity from the selected PostgreSQL headers.
    pub const FIRST_NORMAL: Self =
        Self::from_header_constant(crate::include::FirstNormalTransactionId as u128);
    /// Maximum transaction identity from the selected PostgreSQL headers.
    pub const MAX: Self = Self::from_header_constant(crate::include::MaxTransactionId as u128);

    // Bindgen can represent vendor uint64 constants as usize. Check before narrowing
    // so an out-of-range header constant fails const evaluation instead of truncating.
    pub(crate) const fn from_header_constant(value: u128) -> Self {
        assert!(
            value <= InternalTransactionId::MAX as u128,
            "transaction ID constant exceeds its ABI width"
        );
        Self(value as InternalTransactionId)
    }

    pub const fn from_inner(xid: InternalTransactionId) -> Self {
        Self(xid)
    }

    pub const fn into_inner(self) -> InternalTransactionId {
        self.0
    }
}

impl Default for TransactionId {
    fn default() -> Self {
        Self::INVALID
    }
}

impl From<InternalTransactionId> for TransactionId {
    #[inline]
    fn from(xid: InternalTransactionId) -> Self {
        Self::from_inner(xid)
    }
}

impl From<TransactionId> for InternalTransactionId {
    #[inline]
    fn from(xid: TransactionId) -> Self {
        xid.into_inner()
    }
}

#[cfg(feature = "xid8")]
impl From<u32> for TransactionId {
    #[inline]
    fn from(xid: u32) -> Self {
        Self::from_inner(xid as _)
    }
}

impl From<TransactionId> for crate::Datum {
    fn from(xid: TransactionId) -> Self {
        xid.into_inner().into()
    }
}

/// Convert an `unsigned int` C macro result to a `TransactionId`, widening for 64-bit XIDs.
///
/// Like `CExpression::get_usize`, this goes by the result's C type, so it accepts any
/// `unsigned int` result, not only one that PostgreSQL declares as `TransactionId`.
impl From<CExpression<CValue<CUnsignedInt>>> for TransactionId {
    /// Preserve all 32 bits, zero-extending when the selected transaction ID is wider.
    fn from(value: CExpression<CValue<CUnsignedInt>>) -> Self {
        TransactionId::from_inner(value.get().into())
    }
}

// C uint64 is unsigned long on LP64 and unsigned long long on LLP64.
#[cfg(feature = "xid8")]
impl From<CExpression<CValue<crate::__pgrx_c_macros::CUnsignedLong>>> for TransactionId {
    fn from(value: CExpression<CValue<crate::__pgrx_c_macros::CUnsignedLong>>) -> Self {
        Self::from_inner(value.get().into())
    }
}

#[cfg(feature = "xid8")]
impl From<CExpression<CValue<crate::__pgrx_c_macros::CUnsignedLongLong>>> for TransactionId {
    fn from(value: CExpression<CValue<crate::__pgrx_c_macros::CUnsignedLongLong>>) -> Self {
        Self::from_inner(value.get())
    }
}

unsafe impl SqlTranslatable for TransactionId {
    const TYPE_IDENT: &'static str = pgrx_sql_entity_graph::pgrx_resolved_type!(TransactionId);
    const TYPE_ORIGIN: TypeOrigin = TypeOrigin::External;
    const ARGUMENT_SQL: Result<SqlMappingRef, ArgumentError> = Ok(SqlMappingRef::literal("xid"));
    const RETURN_SQL: Result<ReturnsRef, ReturnsError> =
        Ok(ReturnsRef::One(SqlMappingRef::literal("xid")));
}

impl Debug for TransactionId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.0, f)
    }
}

impl Display for TransactionId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}
