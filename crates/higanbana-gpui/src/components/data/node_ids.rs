//! `NodeIds`: dá um `NodeId` a cada chave do app, sem hash na mão e sem colisão.
use super::tree_state::NodeId;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

/// Interna chaves do app (`NodeKey`, caminho, tupla) como `NodeId`. A mesma chave recebe
/// sempre o mesmo id, então abertos, seleção e foco sobrevivem à remontagem da árvore, e
/// `key` faz o caminho de volta nos callbacks.
///
/// ```ignore
/// ids.begin();                                   // a árvore vai ser remontada
/// let db = ids.add(NodeKey::Connection(id));     // um nó por chamada, repetidas ou não
/// // num callback: match v.ids.key(node) { Some(NodeKey::Connection(id)) => .. }
/// ```
///
/// Os ids são números em sequência: valem enquanto este `NodeIds` existir. Para salvar uma
/// sessão guarde as chaves, não os ids.
#[derive(Debug, Clone)]
pub struct NodeIds<K> {
    keys: Vec<Rc<K>>,
    slots: HashMap<Rc<K>, Slot>,
    pass: u64,
}

#[derive(Debug, Clone, Default)]
struct Slot {
    /// Ids da 1ª, 2ª... ocorrência da chave.
    ids: Vec<NodeId>,
    /// Quantos já saíram por `add` na remontagem `pass`.
    used: usize,
    pass: u64,
}

impl<K> Default for NodeIds<K> {
    fn default() -> Self {
        NodeIds { keys: Vec::new(), slots: HashMap::new(), pass: 0 }
    }
}

impl<K: Eq + Hash> NodeIds<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// O id de `key`, criado na primeira vez.
    pub fn id(&mut self, key: K) -> NodeId {
        self.nth(key, 0)
    }

    /// Começa uma remontagem da árvore: `add` volta a contar as repetições do zero.
    pub fn begin(&mut self) {
        self.pass += 1;
    }

    /// O id do próximo nó com esta chave na remontagem atual. Chaves iguais (funções
    /// sobrecarregadas: mesmo schema, nome e tipo) recebem ids diferentes, pela ordem em que
    /// aparecem, e os mesmos a cada remontagem.
    pub fn add(&mut self, key: K) -> NodeId {
        let pass = self.pass;
        let n = match self.slots.get_mut(&key) {
            Some(s) => {
                if s.pass != pass {
                    (s.pass, s.used) = (pass, 0);
                }
                s.used += 1;
                s.used - 1
            }
            None => 0,
        };
        let id = self.nth(key, n);
        if n == 0
            && let Some(s) = self.keys.get(id as usize).and_then(|k| self.slots.get_mut(k))
        {
            (s.pass, s.used) = (pass, 1);
        }
        id
    }

    fn nth(&mut self, key: K, n: usize) -> NodeId {
        if let Some(&id) = self.slots.get(&key).and_then(|s| s.ids.get(n)) {
            return id;
        }
        let id = self.keys.len() as NodeId;
        let key = Rc::new(key);
        self.keys.push(key.clone());
        self.slots.entry(key).or_default().ids.push(id);
        id
    }

    /// O id de `key` (o da primeira ocorrência), se ela já foi vista.
    pub fn get(&self, key: &K) -> Option<NodeId> {
        self.slots.get(key)?.ids.first().copied()
    }

    /// A chave de `id`.
    pub fn key(&self, id: NodeId) -> Option<&K> {
        self.keys.get(usize::try_from(id).ok()?).map(|k| &**k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesma_chave_tem_sempre_o_mesmo_id_e_volta() {
        let mut ids = NodeIds::new();
        let a = ids.id(("public", "users"));
        let b = ids.id(("public", "orders"));
        assert_ne!(a, b);
        assert_eq!(ids.id(("public", "users")), a);
        assert_eq!(ids.get(&("public", "orders")), Some(b));
        assert_eq!(ids.get(&("x", "y")), None);
        assert_eq!(ids.key(b), Some(&("public", "orders")));
        assert_eq!(ids.key(99), None);
    }

    #[test]
    fn repetidas_ganham_ids_proprios_estaveis_entre_remontagens() {
        let mut ids = NodeIds::new();
        ids.begin();
        let first = [ids.add("f"), ids.add("g"), ids.add("f"), ids.add("f")];
        assert_eq!(first.iter().collect::<std::collections::HashSet<_>>().len(), 4);
        ids.begin();
        assert_eq!([ids.add("f"), ids.add("g"), ids.add("f"), ids.add("f")], first);
        assert_eq!(ids.key(first[3]), Some(&"f"));
        assert_eq!(ids.get(&"f"), Some(first[0]));
        // `id` não conta como ocorrência.
        ids.begin();
        ids.id("f");
        assert_eq!(ids.add("f"), first[0]);
    }
}
