//! Reads an ADO.NET DataSet XML file (plain or diffgram form) into tables of text cells.

use roxmltree::{Document, Node};

#[derive(Debug, Default, PartialEq)]
pub struct DataSet {
    pub tables: Vec<DataTable>,
}

#[derive(Debug, Default, PartialEq)]
pub struct DataTable {
    pub name: String,
    pub columns: Vec<String>,
    /// One entry per row; `None` where the row has no element for that column.
    pub rows: Vec<Vec<Option<String>>>,
}

impl DataSet {
    pub fn table(&self, name: &str) -> Option<&DataTable> {
        self.tables.iter().find(|table| table.name.eq_ignore_ascii_case(name))
    }
}

pub fn parse(xml: &str) -> Result<DataSet, String> {
    let document = Document::parse(xml).map_err(|error| {
        format!("Malformed XML at line {}: {error}", error.pos().row)
    })?;
    let mut data_set = DataSet::default();
    for row in data_root(document.root_element()).children().filter(is_row_element) {
        add_row(&mut data_set, row);
    }
    Ok(data_set)
}

/// The element whose children are the rows, stepping into a diffgram wrapper when present.
fn data_root<'a>(root: Node<'a, 'a>) -> Node<'a, 'a> {
    if root.tag_name().name() != "diffgram" {
        return root;
    }
    root.children()
        .filter(Node::is_element)
        .find(|child| !matches!(child.tag_name().name(), "before" | "errors"))
        .unwrap_or(root)
}

fn is_row_element(node: &Node) -> bool {
    node.is_element() && node.tag_name().name() != "schema"
}

/// Adds one row; child elements that have their own child elements are rows of a nested table.
fn add_row(data_set: &mut DataSet, row: Node) {
    let mut cells: Vec<(String, String)> = Vec::new();
    for child in row.children().filter(Node::is_element) {
        if child.children().any(|grandchild| grandchild.is_element()) {
            add_row(data_set, child);
        } else {
            cells.push((decode_name(child.tag_name().name()), child.text().unwrap_or("").to_string()));
        }
    }
    let table = table_mut(data_set, &decode_name(row.tag_name().name()));
    for (column, _) in &cells {
        if !table.columns.contains(column) {
            table.columns.push(column.clone());
            for existing in &mut table.rows {
                existing.push(None);
            }
        }
    }
    let mut values = vec![None; table.columns.len()];
    for (column, value) in cells {
        let index = table.columns.iter().position(|existing| *existing == column).unwrap_or_default();
        values[index] = Some(value);
    }
    table.rows.push(values);
}

/// Undoes .NET `XmlConvert.EncodeName`: `Customer_x0020_Name` is the column "Customer Name".
pub fn decode_name(name: &str) -> String {
    let mut decoded = String::new();
    let mut rest = name;
    while let Some(start) = rest.find("_x") {
        let candidate = &rest[start + 2..];
        let hex = candidate.get(..4).filter(|hex| hex.chars().all(|c| c.is_ascii_hexdigit()));
        let character = hex.and_then(|hex| u32::from_str_radix(hex, 16).ok()).and_then(char::from_u32);
        match character {
            Some(character) if candidate[4..].starts_with('_') => {
                decoded.push_str(&rest[..start]);
                decoded.push(character);
                rest = &candidate[5..];
            }
            _ => {
                decoded.push_str(&rest[..start + 2]);
                rest = candidate;
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

fn table_mut<'a>(data_set: &'a mut DataSet, name: &str) -> &'a mut DataTable {
    if let Some(index) = data_set.tables.iter().position(|table| table.name == name) {
        return &mut data_set.tables[index];
    }
    data_set.tables.push(DataTable { name: name.to_string(), ..DataTable::default() });
    data_set.tables.last_mut().expect("just pushed")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = r#"<?xml version="1.0" standalone="yes"?>
<NewDataSet>
  <xs:schema id="NewDataSet" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="Orders"/></xs:schema>
  <Orders><OrderID>1</OrderID><Amount>10.5</Amount></Orders>
  <Orders><OrderID>2</OrderID></Orders>
  <Customer><Name>Công ty A</Name></Customer>
</NewDataSet>"#;

    const DIFFGRAM: &str = r#"<diffgr:diffgram xmlns:msdata="urn:schemas-microsoft-com:xml-msdata" xmlns:diffgr="urn:schemas-microsoft-com:xml-diffgram-v1">
  <NewDataSet>
    <Orders diffgr:id="Orders1" msdata:rowOrder="0"><OrderID>7</OrderID></Orders>
  </NewDataSet>
  <diffgr:before><Orders><OrderID>999</OrderID></Orders></diffgr:before>
</diffgr:diffgram>"#;

    #[test]
    fn plain_form_with_schema_and_missing_cells() {
        let data_set = parse(PLAIN).unwrap();
        let orders = data_set.table("orders").unwrap();
        assert_eq!(orders.columns, ["OrderID", "Amount"]);
        assert_eq!(orders.rows[0], [Some("1".into()), Some("10.5".into())]);
        assert_eq!(orders.rows[1], [Some("2".into()), None]);
        assert_eq!(data_set.table("Customer").unwrap().rows[0], [Some("Công ty A".into())]);
        assert!(data_set.table("schema").is_none());
    }

    #[test]
    fn diffgram_form_skips_before_section() {
        let data_set = parse(DIFFGRAM).unwrap();
        assert_eq!(data_set.tables.len(), 1);
        assert_eq!(data_set.tables[0].rows, [[Some("7".to_string())]]);
    }

    #[test]
    fn encoded_names_are_decoded() {
        assert_eq!(decode_name("Customer_x0020_Name"), "Customer Name");
        assert_eq!(decode_name("Order_x"), "Order_x");
        assert_eq!(decode_name("a_x0041_b_x0042_"), "aAbB");
    }

    #[test]
    fn malformed_xml_names_the_line() {
        let error = parse("<NewDataSet>\n<Orders>\n</NewDataSet>").unwrap_err();
        assert!(error.starts_with("Malformed XML at line 3"), "{error}");
    }
}
