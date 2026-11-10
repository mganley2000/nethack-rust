/// Declares an enum whose serialized form is the C identifier it came from
/// (`M1_FLY`, `AD_FIRE`, ...), so RON catalogs can be grepped against the
/// C headers while Rust code uses idiomatic variant names.
#[macro_export]
macro_rules! c_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident { $($variant:ident = $cname:literal),* $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
                 serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $( #[serde(rename = $cname)] $variant ),*
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),*];

            pub fn c_name(self) -> &'static str {
                match self { $($name::$variant => $cname),* }
            }

            pub fn from_c_name(s: &str) -> Option<Self> {
                match s { $($cname => Some($name::$variant),)* _ => None }
            }
        }
    };
}
