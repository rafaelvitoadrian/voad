# Third-party notices

VOAD's [MIT license](LICENSE) covers the project's own work. Dependencies and assets retain their respective copyright and license terms.

| Component | Source and notices |
|---|---|
| Modified oracle-rs driver | [Local changes](vendor/oracle-rs/VOAD.md), [MIT](vendor/oracle-rs/LICENSE-MIT) or [Apache 2.0](vendor/oracle-rs/LICENSE-APACHE) |
| Inter | [License and attribution](assets/fonts/Inter-LICENSE.txt) |
| DejaVu Sans | [License and attribution](assets/fonts/DejaVu-LICENSE.txt) |

The Rust dependency graph is available with `cargo tree --locked`. Review the complete resolved dependency licenses and notices before redistributing binaries. This list identifies bundled source and font files and does not certify every transitive dependency. The VOAD icons use the project's [Blender models](scripts/icons/models.tsv).

Oracle Database and optional external software are not distributed under the VOAD license. Their names identify the systems that VOAD can interact with. Their respective owners retain their rights. No endorsement is implied.

Development builds after v1.4.56 include `DEPENDENCIES.txt` in the installer, ZIP and Linux archive. Generate it with `python3 scripts/dependency-notices.py`. It lists Cargo metadata for both targets, including optional and build dependencies, license and notice files shipped by registry crates (including nested notices), and font notices from epaint_default_fonts. The inventory can include packages that are not linked. Review nested sources and upstream notices separately, especially for packages missing license files. A bundled notice may cover optional source or assets excluded from the binary. Obtain the unmodified option-ext 0.2.0 source under MPL-2.0 from [crates.io](https://crates.io/crates/option-ext/0.2.0).
