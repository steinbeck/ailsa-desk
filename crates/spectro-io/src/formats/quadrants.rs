//! 2D data that may be complex in both dimensions, as JEOL and NMRPipe store them.

/// Up to four parts of `rows * columns` numbers each. The first letter stands for the slow, the second for the fast
/// dimension: `ir` is imaginary in the slow and real in the fast one.
#[derive(Debug, Default)]
pub struct Quadrants {
    pub rows: usize,
    pub columns: usize,
    pub rr: Vec<f64>,
    pub ri: Option<Vec<f64>>,
    pub ir: Option<Vec<f64>>,
    pub ii: Option<Vec<f64>>,
}

pub const IMAGINARY_ROWS_LEFT_OUT: &str =
    "the imaginary part of the indirect dimension was left out; its phase cannot be changed any more";

impl Quadrants {
    /// Exchanges the two dimensions.
    pub fn transpose(self) -> Self {
        let turn = |part: Vec<f64>| {
            let mut turned = Vec::with_capacity(part.len());
            for column in 0..self.columns {
                turned.extend(part.iter().skip(column).step_by(self.columns.max(1)));
            }
            turned
        };
        Self {
            rows: self.columns,
            columns: self.rows,
            rr: turn(self.rr),
            ri: self.ir.map(turn),
            ir: self.ri.map(turn),
            ii: self.ii.map(turn),
        }
    }

    pub fn negate_imaginary_rows(&mut self) {
        self.ir.iter_mut().chain(&mut self.ii).flatten().for_each(|v| *v = -*v);
    }

    /// Puts the imaginary row of each pair before the real one.
    pub fn exchange_rows_of_pairs(&mut self) {
        if let Some(ir) = &mut self.ir {
            std::mem::swap(&mut self.rr, ir);
        }
        std::mem::swap(&mut self.ri, &mut self.ii);
    }

    /// Real and imaginary part of the fast dimension. If the slow dimension is complex, its real and imaginary rows
    /// alternate.
    pub fn into_rows(self) -> (Vec<f64>, Option<Vec<f64>>) {
        let columns = self.columns;
        match self.ir {
            Some(ir) => {
                let im = self.ri.zip(self.ii).map(|(a, b)| alternate(&a, &b, columns));
                (alternate(&self.rr, &ir, columns), im)
            }
            None => (self.rr, self.ri),
        }
    }
}

fn alternate(first: &[f64], second: &[f64], columns: usize) -> Vec<f64> {
    let columns = columns.max(1);
    let pairs = first.chunks_exact(columns).zip(second.chunks_exact(columns));
    let mut rows = Vec::with_capacity(first.len().saturating_add(second.len()));
    pairs.for_each(|(a, b)| {
        rows.extend_from_slice(a);
        rows.extend_from_slice(b);
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transposing_exchanges_the_imaginary_parts() {
        let data = Quadrants {
            rows: 2,
            columns: 3,
            rr: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
            ri: Some(vec![10.0, 20.0, 30.0, 40.0, 50.0, 60.0]),
            ir: None,
            ii: None,
        };
        let turned = data.transpose();
        assert_eq!((turned.rows, turned.columns), (3, 2));
        assert_eq!(turned.rr, [1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);
        let (re, im) = turned.into_rows();
        assert_eq!(re, [1.0, 4.0, 10.0, 40.0, 2.0, 5.0, 20.0, 50.0, 3.0, 6.0, 30.0, 60.0]);
        assert_eq!(im, None);
    }
}
