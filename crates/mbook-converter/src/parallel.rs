//! Work on every item of a list: on all cores at once with the `rayon`
//! feature, one item after another without it.

/// `work` applied to every item, the results in the order of the items.
pub(crate) fn map<T, R>(items: &[T], work: impl Fn(&T) -> R + Sync + Send) -> Vec<R>
where
    T: Sync,
    R: Send,
{
    #[cfg(feature = "rayon")]
    {
        use rayon::prelude::*;
        items.par_iter().map(work).collect()
    }
    #[cfg(not(feature = "rayon"))]
    {
        items.iter().map(work).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::map;

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..1000).collect();
        let doubled = map(&items, |item| item * 2);
        assert_eq!(
            doubled,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
    }

    #[test]
    fn no_items_give_no_results() {
        assert_eq!(map(&[] as &[u8], |item| *item), Vec::<u8>::new());
    }
}
