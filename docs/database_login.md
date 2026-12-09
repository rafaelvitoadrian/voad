# Database Login

Click **New Connection**. Select a saved login to restore its user, connection settings and masked password. **Save Pwd** enables password storage. If the record has no stored credential, enter the password and use **Connect**, or use **Edit Login Record → Post**. Clear **Save Pwd** to remove the encrypted credential from the local store. A record migrated without its encryption context needs its password entered once again. **Auto Connect** uses the encrypted password at startup.

The toolbar provides **Add Login Record**, **Add Login Records** (the adjacent dropdown), **Edit**, **Delete**, **Test Connections**, **Connection Bar Button Order**, **Import**, **Export**, **TNSPing**, **TNSNames Editor** and **Refresh**. Drag a login column header onto the strip above the grid to group it. Double-click a connection to open it. Test authenticates without opening a workspace or changing history. Portable exports can include passwords encrypted with an explicit passphrase.

- **TNS** resolves the selected alias using `tnsnames.ora`. Use **Send to Direct tab** to copy the resolved host, port, service or SID, protocol and instance.
- **Direct** accepts service name or SID. **more** reveals TCP/TCPS, instance name and the TLS wallet path.
- **LDAP** resolves `orclNetDescString` for an alias under `DEFAULT_ADMIN_CONTEXT`. Configure `DIRECTORY_SERVERS` in `ldap.ora`, or supply `DIRECTORY_SERVER_URL=ldaps://directory.example.org:636` to require TLS. Directory lookups are anonymous. A resolved `host:port/service` also works.
- **Execute action upon connection** accepts a local SQL script and an optional JSON object of string substitutions. Only successfully authenticated sessions run actions, and imported records require actions to be enabled again.

The toolbar icons are from the Toad 14 DFM asset archive. The supplied newer Windows screenshots guide the layout. Native Oracle Thin is the available client. The OCI client picker, integrated SSH tunneling and the original Toad Automation Designer format are outside the current implementation.

Run `cargo test` for storage and form validation. The opt-in `oracle_login_check_save_reopen_and_connect` test authenticates against Oracle XE, reopens the SQLite store, authenticates using the restored password, rejects invalid credentials and SID, and validates the effect of removing the saved password. Set `VOAD_TEST_LOGIN_TNS_ALIAS` and `VOAD_TEST_LOGIN_LDAP_ALIAS` to include alias resolution in that test.
