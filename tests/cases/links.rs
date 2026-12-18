use crate::links::{reads, Read};
use crate::support::{case, Disk};
use std::path::Path;

fn disk(name: &str) -> Disk {
    Disk(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("cases")
            .join(name),
    )
}

fn read(path: &str, line: u32, via: &str, folder: bool) -> Read {
    Read {
        path: path.into(),
        line,
        via: via.into(),
        folder,
    }
}

#[test]
fn a_function_reads_its_handler_and_the_folder_it_is_packed_from() {
    let shop = case("shop");
    let api = shop.module("modules/api").unwrap();
    let orders = api.find("aws_lambda_function.orders").unwrap();
    assert_eq!(
        reads(&shop, api, orders, &disk("shop")),
        [
            read("modules/api/src/index.js", 9, "handler", false),
            // Through the archive it is made of.
            read("modules/api/src", 0, "filename", true),
        ]
    );
}

#[test]
fn a_template_is_read_by_what_fills_it_in() {
    let shop = case("shop");
    let api = shop.module("modules/api").unwrap();
    let this = api.find("aws_apigatewayv2_api.this").unwrap();
    assert_eq!(
        reads(&shop, api, this, &disk("shop")),
        [read("modules/api/templates/openapi.yaml", 0, "body", false)]
    );
    // What reads nothing of the project has nothing said.
    let role = api.find("aws_iam_role.orders").unwrap();
    assert_eq!(reads(&shop, api, role, &disk("shop")), []);
}

#[test]
fn a_handler_is_found_under_dotted_folders() {
    let mall = case("mall");
    let module = mall.module("").unwrap();
    let notify = module.find("alicloud_fc_function.notify").unwrap();
    // `notify.main.handler` is `handler` in `notify/main.py`; the archive
    // named beside it is not in the project, and is left out.
    assert_eq!(
        reads(&mall, module, notify, &disk("mall")),
        [read("functions/notify/main.py", 8, "handler", false)]
    );
    let web = module.find("alicloud_instance.web").unwrap();
    assert_eq!(
        reads(&mall, module, web, &disk("mall")),
        [read("scripts/bootstrap.sh", 0, "user_data", false)]
    );
}
