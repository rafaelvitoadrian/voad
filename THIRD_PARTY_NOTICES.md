# Third-party notices

VOAD's [MIT license](LICENSE) covers the project's own work. Dependencies and assets retain their respective copyright and license terms.

| Component | Source and notices |
|---|---|
| Modified oracle-rs driver | [Local changes](vendor/oracle-rs/VOAD.md), [MIT](vendor/oracle-rs/LICENSE-MIT) or [Apache 2.0](vendor/oracle-rs/LICENSE-APACHE) |
| Inter | [License and attribution](assets/fonts/Inter-LICENSE.txt) |
| DejaVu Sans | [License and attribution](assets/fonts/DejaVu-LICENSE.txt) |

The Rust dependency graph is available with `cargo tree --locked`. Review the complete resolved dependency licenses and notices before redistributing binaries. This list identifies bundled source and font files and does not certify every transitive dependency. The VOAD icons use the project's [Blender models](scripts/icons/models.tsv).

Oracle Database and optional external software are not distributed under the VOAD license. Their names identify the systems that VOAD can interact with. Their respective owners retain their rights. No endorsement is implied.
