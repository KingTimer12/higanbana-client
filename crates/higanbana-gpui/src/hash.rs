//! Hash rápido para chaves internas (textos do layout, ids de elementos). Sem semente ao acaso:
//! as chaves vêm do próprio app, não de fora.
use std::collections::HashMap;
use std::hash::BuildHasher;

pub(crate) type FastMap<K, V> = HashMap<K, V, foldhash::fast::FixedState>;

/// Hasher das chaves de 64 bits que valem pelo conteúdo (ninguém compara o original depois).
pub(crate) type KeyHasher = foldhash::quality::FoldHasher<'static>;

pub(crate) fn key_hasher() -> KeyHasher {
    foldhash::quality::FixedState::default().build_hasher()
}
