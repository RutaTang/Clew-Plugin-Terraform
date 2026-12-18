# Terraform for Clew

A [Clew](https://github.com/RutaTang/Clew) plugin that shows a Terraform project as what it is: **what it makes, what uses what, and what is open to anyone.**

Terraform spreads one piece of infrastructure over many files, and a resource says what it depends on only through the names inside its arguments. This plugin reads every module in the project, follows those names through locals, variables and module outputs, and draws the result.

It works with any provider. What is open to anyone is worked out for AWS, Alibaba Cloud, Google Cloud, Azure, Tencent Cloud and Huawei Cloud. OpenTofu's `.tofu` files work too.

![Clew with the Terraform list on the left, and a module's page: its numbers, what to look at first, and a diagram of which resources use which](docs/terraform.png)

## Install

It needs Clew 0.11.0 or later. In Clew, open **Settings → Plugins**, find **Terraform** under the plugin registry and press **Install**. It adds three things:

- **A cloud icon on the right** opens a page about the whole project.
- **A Terraform list in the sidebar** (in its ⋯ menu) shows the module you are reading, grouped by what each resource is for. It follows the file you have open.
- **Terraform in Project Graphs** draws every resource of every module in one graph.

It only reads the open project's files. It connects to nothing, runs nothing, and never reads your state.

## What it shows

A module's page begins with **Look At First**, what is open or likely wrong:

- a firewall or security group rule open to the whole internet, in red when it opens SSH, Remote Desktop or a database port
- a module call that hands its module such a rule
- a bucket or a database anyone can reach
- a policy that lets anyone in, or allows every action on every resource
- a password, token or access key written into the code or a `.tfvars` file
- a name that is used but declared nowhere
- a module call that sets something its module doesn't take, or leaves out something it needs

**Connections** is a diagram of the module. Whatever uses something stands left of it, so what everything rests on is at the right. Click a card to see what it is joined to, and click it again to open it.

A big module is drawn by kind, so it stays readable: one card says "6 Route Tables", under the part they play. Open that card for the six of them, between what uses them and what they use.

Under it are the module's resources, data sources, module calls, variables, outputs, providers, and where its state is kept.

Press anything, there or in the sidebar, for its own page:

![The page of a Lambda function: a secret written into it, a diagram of what uses it and what it uses, the code it runs, and its arguments](docs/resource.png)

- what is worth a look in it
- a diagram of what uses it and what it uses, with the argument on each line
- the files it reads: a function's handler at its line, a template, a script
- its arguments, with secrets hidden
- for a variable, where it is set: by which module call, and in which `.tfvars` file

A project with several modules also gets a diagram of which module calls which, and a table of what it calls from a registry or from git: the versions asked for, and how many modules call each.

## Any provider

![The same page for a project on Alibaba Cloud](docs/alibaba-cloud.png)

Resources are grouped by what they are for, from their type's name, so a provider the plugin has never heard of still lands in the right group most of the time. What it can't place is under Other.

## What the icons mean

Point at an icon to see its label.

| Icon | What it is |
|---|---|
| Globe | Network: networks, subnets, gateways, load balancers, DNS |
| Server | Compute: machines, containers, clusters |
| ƒ | Functions |
| Bucket | Storage |
| Cylinder | Databases and caches |
| Bell | Messaging: queues, topics, events |
| Two people | Identity: users, roles, policies |
| Shield | Security: firewall rules, keys, certificates, secrets |
| Pie chart | Monitoring: logs, alarms, dashboards |
| Cloud | Other |
| `</>` | A module |
| Eye | A data source: something looked up, not made |
| Pencil | A variable |
| Plug | An output |
| Funnel | A local |

A mark at the end of a row says something in it is worth a look. Red is for what is open or exposed now, amber for what may be wrong.

| Mark | Label |
|---|---|
| Globe | Open to Anyone |
| Key | Secret Written Out |
| Padlock | Allows Everything |
| Question mark | Uses a Name Not Declared |
| Exclamation mark | Does Not Fit Its Module |

## How far to trust it

- **It reads the code, not the cloud.** It shows what the project says it makes. What was changed by hand, or what a `count` or `for_each` comes to when Terraform runs, it can't know.
- **It only judges what is written out.** A rule whose address range comes from a variable isn't called open, and a password that comes from a variable isn't called a secret.
- **A module from a registry or from git is a box.** It shows that the module is called and what is passed in, not what is inside. A rule passed in that is open to anyone is still called out.
- **It isn't a security audit.** A short list means it found little, not that there is nothing to find. A scanner such as Trivy or Checkov is for that.

It reads `.tf`, `.tofu`, `.tf.json`, `.tofu.json`, `.tfvars` and `.tfvars.json`. It skips `.terraform`, `.terragrunt-cache` and `cdktf.out`.

## Work on it

The code is in `src/`. Everything but the pages is plain Rust with no dependencies, with tests that run on your computer:

```bash
cargo test --manifest-path tests/Cargo.toml
```

Clew builds the plugin itself. Copy `plugin.toml` and `src/` into `plugins/source/terraform` in Clew's data folder (`~/Library/Application Support/clew` on a Mac, `~/.local/share/clew` on Linux), and ask an agent connected to Clew to build and install it. [Clew's plugin guide](https://github.com/RutaTang/Clew/blob/main/docs/plugins.md) says more.

This plugin isn't made or endorsed by HashiCorp.
