use serde::{Serialize, Serializer};
use crate::Deb822Items;
use crate::transform_deb_822::parse_deb_822::{Deb822Item, Deb822Value};

impl Serialize for Deb822Value {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer
    {
        match self {
            Deb822Value::Str(s) => s.serialize(serializer),
            Deb822Value::Entries(e) => e.serialize(serializer),
        }
    }
}

impl Serialize for Deb822Items {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer
    {
        serializer.collect_map(self.0)
    }
}
