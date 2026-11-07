use crate::types::collection_coords::{CollectionFilter, SuggestibleSca};
use crate::types::package_filter::{PackageFilter, SuggestiblePackages};
use clap::{Args, Parser};
use std::env;
use std::path::PathBuf;
use crate::cache;

#[derive(Debug, Clone, Parser)]
pub struct Cli {
    #[arg(long, env, default_value = "/var/cache/madison-ext/")]
    pub cache_dir: PathBuf,

    #[command(flatten)]
    pub run_args: RunArgs,
}

impl Cli {
    pub fn parse_and_set_env() -> RunArgs {
        let cli = Self::parse();
        cache::path_rules::init_dir_var(cli.cache_dir);
        cli.run_args
    }
}

/// Inspect a Debian package archive and display metadata for packages therein.
#[derive(Debug, Clone, Args)]
pub struct RunArgs {
    /// use the Debian repository at URL, fuzzily resolving if possible
    pub url: String,

    #[command(flatten)]
    pub sca: CollectionFilter,

    #[command(flatten)]
    pub packages: PackageFilter,
}

#[derive(Debug, PartialEq)]
pub enum SuggestibleRunArgs {
    Url(String),
    Sca(SuggestibleSca),
    Packages(SuggestiblePackages),
}

pub trait Filter<T> {
    fn matches(&self, item: &T) -> bool;
}

pub trait AutocompleteFilter<T> {
    type Field;
    type Completion: IntoIterator;

    /// Checks that a candidate autocompletion does not already match other input
    /// provided within [self], and can complete [partial_input]. If it can, returns
    /// the full value for [partial_input]. Otherwise, returns empty value.
    fn autocomplete_matches(&self, candidate: T, partial_input: &Self::Field) -> Self::Completion;
}

pub mod collection_coords {
    use crate::{consts::DIST, transform_deb_822::process_release_file::ReleaseFileRef, types::{AutocompleteFilter, Filter}};
    use clap::{Arg, ArgMatches, Args, Command, FromArgMatches, arg};
    use std::{array, iter::zip};

    #[derive(Debug, Clone, Default)]
    pub struct CollectionCoords<T = String> {
        pub suite: T,
        pub component: T,
        pub architecture: T,
    }

    impl<T> CollectionCoords<T> {
        pub fn as_refs(&self) -> CollectionCoords<&'_ T> {
            CollectionCoords {
                suite: &self.suite,
                component: &self.component,
                architecture: &self.architecture,
            }
        }

        pub fn iter(&self) -> impl Iterator<Item = &'_ T> {
            self.as_refs().into_iter()
        }

        pub fn map<R>(self, map: impl Fn(T) -> R) -> CollectionCoords<R> {
            CollectionCoords {
                suite: map(self.suite),
                component: map(self.component),
                architecture: map(self.architecture),
            }
        }
    }

    impl<T> TryFrom<Vec<T>> for CollectionCoords<T> {
        type Error = Vec<T>;
        fn try_from(value: Vec<T>) -> Result<Self, Self::Error> {
            let [suite, component, architecture] = value.try_into()?;
            Ok(CollectionCoords { suite, component, architecture })
        }
    }

    impl<T> IntoIterator for CollectionCoords<T> {
        type Item = T;
        type IntoIter = array::IntoIter<T, 3>;
        fn into_iter(self) -> Self::IntoIter {
            let CollectionCoords { suite, component, architecture } = self;
            [suite, component, architecture].into_iter()
        }
    }

    /// Returns [None] if the provided ref does not point to specific
    /// collection in a structured APT repository.
    pub fn collection_info(package_index_file: &ReleaseFileRef) -> Option<CollectionCoords<&str>> {
        let mut out: CollectionCoords<_> = package_index_file.url.path_segments().unwrap()
            .filter(|s| !s.is_empty())
            .skip_while(|&path_segment| path_segment != DIST).skip(1)
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        out.architecture = out.architecture.strip_prefix("binary-").unwrap_or(out.architecture);

        Some(out)
    }

    /// A set of optional criteria that can be used to filter
    /// package index files (Packages/Sources[.gz, .xz, ...])
    /// (each of which corresponds to one "collection").
    /// 
    /// Note that the default value (no filters specified) must
    /// be used for flat repositories, as they do not have any 
    /// of these properties.
    pub type CollectionFilter = CollectionCoords<Vec<String>>;

    #[derive(Debug, PartialEq)]
    pub enum SuggestibleSca {
        Suite(String),
        Component(String),
        Architecture(String),
    }

    impl Filter<ReleaseFileRef> for CollectionFilter {
        fn matches(&self, package_index_file: &ReleaseFileRef) -> bool {
            let Some(actual) = collection_info(&package_index_file) else {
                return self.iter().all(|x| x.is_empty());
            };
            zip(self.iter(), actual).all(|(self_values, act)|
                self_values.is_empty() ||
                self_values.iter().any(|self_value| self_value == act)
            )
        }
    }

    impl AutocompleteFilter<ReleaseFileRef> for CollectionFilter {
        type Field = SuggestibleSca;
        type Completion = Option<String>;
    
        fn autocomplete_matches(&self, candidate: ReleaseFileRef, partial_input: &Self::Field) -> Self::Completion {
            use SuggestibleSca::*;

            let Some(candidate) = collection_info(&candidate) else { return None };
            let suite_matches_other = self.suite.iter().any(|x| x == candidate.suite);
            let component_matches_other = self.component.iter().any(|x| x == candidate.component);
            let architecture_matches_other = self.architecture.iter().any(|x| x == candidate.architecture);

            match partial_input {
                Suite(_) if suite_matches_other => None,
                Suite(partial_input) if candidate.suite.starts_with(partial_input) => Some(candidate.suite.to_owned()),
                Suite(_) => None,
                _ if !(self.suite.is_empty() || suite_matches_other) => None,

                Component(_) if component_matches_other => None,
                Component(partial_input) if candidate.component.starts_with(partial_input) => Some(candidate.component.to_owned()),
                Component(_) => None,
                _ if !(self.component.is_empty() || component_matches_other) => None,

                Architecture(_) if architecture_matches_other => None,
                Architecture(partial_input) if candidate.architecture.starts_with(partial_input) => Some(candidate.architecture.to_owned()),
                Architecture(_) => None,
            }
        }
        
    }

    impl CollectionFilter {
        fn generate_args() -> [Arg; 3] {[
            arg!(-s --suite <SUITE> ... "only show info for SUITE(s)"),
            arg!(-c --component <COMPONENT> ... "only show info for COMPONENT(s)"),
            arg!(-a --architecture <ARCH> ... "only show info for ARCH(es)"),
        ]}
    }

    impl FromArgMatches for CollectionFilter {
        fn from_arg_matches(arg_matches: &ArgMatches) -> clap::error::Result<Self> {
            let mut out = Self::default();
            out.update_from_arg_matches(arg_matches)?;
            Ok(out)
        }

        fn update_from_arg_matches(&mut self, arg_matches: &ArgMatches) -> clap::error::Result<()> {
            if let Some(values) = arg_matches.get_many::<&str>("suite") {
                self.suite = values.into_iter().map(|&x| x.to_owned()).collect()
            }
            if let Some(values) = arg_matches.get_many::<&str>("component") {
                self.component = values.into_iter().map(|&x| x.to_owned()).collect()
            }
            if let Some(values) = arg_matches.get_many::<&str>("architecture") {
                self.architecture = values.into_iter().map(|&x| x.to_owned()).collect()
            }
            Ok(())
        }
    }

    impl Args for CollectionFilter {
        fn augment_args(cmd: Command) -> Command {
            cmd.args(Self::generate_args())
        }
        fn augment_args_for_update(cmd: Command) -> Command {
            cmd.args(Self::generate_args().map(|arg| arg.required(false)))
        }
    }
}

pub mod package_filter {
    use super::Filter;
    use crate::any;
    use crate::transform_deb_822::parse_deb_822::Deb822Entry;
    use crate::transform_deb_822::parse_deb_822::Deb822Item;
    use crate::transform_deb_822::parse_deb_822::Deb822Value;
    use crate::types::AutocompleteFilter;
    use clap::Args;

    /// The filters that are applied within a single package index file.
    #[derive(Debug, Clone, Args)]
    #[command(rename_all = "kebab-case")]
    pub struct PackageFilter {
        /// display only packages with names in PACKAGE_NAMES
        pub package_names: Vec<String>,

        /// show info for binary children of source packages
        #[arg(short = 'S', long)]
        pub source_and_binary: bool,
    }

    #[derive(Debug, PartialEq)]
    pub enum SuggestiblePackages {
        Packages(String),
    }

    impl Filter<Deb822Entry> for PackageFilter {
        /// Filter using `package_names`, matching it against the `Package` 
        /// field as well as, if `source_and_binary` is true, the `Source`
        /// field.
        fn matches(&self, (key, value): &Deb822Entry) -> bool {
            if 
                let Deb822Value::Str(value) = value
                && any![
                    key == "Package",
                    self.source_and_binary && key == "Source",
                ]
            {
                self.package_names.is_empty()
                || self.package_names.contains(value)
            } 
            else 
            {
                false
            }
        }
    }

    impl AutocompleteFilter<Deb822Entry> for PackageFilter {
        type Field = SuggestiblePackages;
        type Completion = Option<String>;
    
        fn autocomplete_matches(&self, (key, candidate_value): Deb822Entry, partial_input: &Self::Field) -> Self::Completion {
            match partial_input {
                SuggestiblePackages::Packages(partial_input) => {
                    if 
                        let Deb822Value::Str(candidate_value) = candidate_value
                        && any![
                            key == "Package",
                            self.source_and_binary && key == "Source",
                        ]
                        && partial_input.starts_with(partial_input)
                        && !self.package_names.iter().any(|existing_package_name|
                            partial_input.starts_with(existing_package_name)
                        )
                    {
                        Some(candidate_value)
                    }
                    else 
                    {
                        None
                    }
                },
            }
        }
        
    }

    impl Filter<Deb822Item> for PackageFilter {
        fn matches(&self, item: &Deb822Item) -> bool {
            item.iter().any(|entry| self.matches(entry))
        }
    }

    impl AutocompleteFilter<Deb822Item> for PackageFilter {
        type Field = SuggestiblePackages;
        type Completion = Vec<String>;
        
        fn autocomplete_matches(&self, candidate: Deb822Item, partial_input: &Self::Field) -> Self::Completion {
            candidate.into_iter().filter_map(|entry| self.autocomplete_matches(entry, partial_input)).collect()
        }
        
    }
}

pub mod release_cache_result {
    /// Result for use when querying a master Release file's cache file.
    pub enum ReleaseCacheResult<T, E = anyhow::Error> {
        Ok(T),
        NotARepository,
        Err(E)
    }

    impl<T, E> ReleaseCacheResult<T, E> {
        pub fn map<R>(self, f: impl FnOnce(T) -> R) -> ReleaseCacheResult<R, E> {
            use ReleaseCacheResult::*;
            match self {
                Ok(t) => Ok(f(t)),
                NotARepository => NotARepository,
                Err(e) => Err(e),
            }
        }
    }

    impl<T, E> From<Result<Option<T>, E>> for ReleaseCacheResult<T, E> {
        fn from(value: Result<Option<T>, E>) -> Self {
            match value {
                Result::Ok(Some(t)) => ReleaseCacheResult::Ok(t),
                Result::Ok(None) => ReleaseCacheResult::NotARepository,
                Result::Err(e) => ReleaseCacheResult::Err(e),
            }
        }
    }

    impl<T, E> From<ReleaseCacheResult<T, E>> for Result<Option<T>, E> {
        fn from(value: ReleaseCacheResult<T, E>) -> Self {
            match value {
                ReleaseCacheResult::Ok(t) => Result::Ok(Some(t)),
                ReleaseCacheResult::NotARepository => Result::Ok(None),
                ReleaseCacheResult::Err(e) => Result::Err(e),
            }
        }
    }
}