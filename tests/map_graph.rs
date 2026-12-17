use rosetta::map::graph::{check, Child, Graph};
use rosetta::map::read::{read_area, read_data, read_system};
use rosetta::map::{Area, Map, Problem, Procedure};

const SYSTEM: &str = "# Shop\n\nThe shop sells things. Start with the Checkout area.\n";

const CHECKOUT: &str = "# Checkout

Checkout takes payment. Open Pay to start, and Refund to undo. Validate and Lookup serve Pay.

## Pay

When the cart checks out, charge the card.

1. [Validate the card](checkout/validate), then charge it.
2. Charge the card.

## Validate

Checks the card number.

1. [Look up the issuer](checkout/lookup).

## Lookup

Finds the issuer.

## Refund

When the user requests a refund, return the money.

1. Charge back:
   1. [Validate again](checkout/validate)
";

fn area(id: &str, source: &str) -> Area {
    let (area, problems) = read_area(&format!(".rosetta/areas/{id}.md"), id, source);
    assert_eq!(problems, vec![], "fixture {id} must read cleanly");
    area.unwrap()
}

fn data_file(name: &str, source: &str) -> Vec<Procedure> {
    let (procs, problems) = read_data(&format!(".rosetta/data/{name}.md"), source);
    assert_eq!(problems, vec![], "data fixture {name} must read cleanly");
    procs
}

fn map(system: &str, areas: Vec<Area>) -> Map {
    map_with_data(system, areas, Vec::new())
}

fn map_with_data(system: &str, areas: Vec<Area>, data: Vec<Procedure>) -> Map {
    let (system, problems) = read_system(".rosetta/system.md", system);
    assert_eq!(problems, vec![]);
    Map {
        system,
        areas,
        data,
        swarm: None,
        problems: Vec::new(),
    }
}

fn checkout_map() -> Map {
    map(SYSTEM, vec![area("checkout", CHECKOUT)])
}

fn problem(file: &str, line: usize, message: &str) -> Problem {
    Problem {
        file: file.to_string(),
        line,
        message: message.to_string(),
    }
}

#[test]
fn links_resolve_in_step_order_including_nested_steps() {
    let map = checkout_map();
    let graph = Graph::new(&map);
    assert_eq!(graph.links_from("checkout/pay"), vec!["checkout/validate"]);
    assert_eq!(
        graph.links_from("checkout/refund"),
        vec!["checkout/validate"]
    );
    assert_eq!(graph.links_from("checkout/lookup"), Vec::<String>::new());
    assert_eq!(graph.links_from("nowhere/x"), Vec::<String>::new());
    assert_eq!(graph.procedure("checkout/pay").unwrap().name, "Pay");
    assert!(graph.procedure("checkout/nope").is_none());
}

#[test]
fn entry_points_are_in_map_order() {
    let map = checkout_map();
    assert_eq!(
        Graph::new(&map).entry_points(),
        vec!["checkout/pay", "checkout/refund"]
    );
}

#[test]
fn reachable_through_two_hops() {
    let map = checkout_map();
    let reached = Graph::new(&map).reachable_from("checkout/pay");
    let expected = ["checkout/lookup", "checkout/pay", "checkout/validate"];
    assert_eq!(
        reached.iter().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
    assert!(Graph::new(&map).reachable_from("checkout/nope").is_empty());
}

#[test]
fn a_cycle_terminates_and_reaches_both_procedures() {
    let cycle = "# Loop

Loops forever. Open Start to begin.

## Start

When started, enter the loop.

1. [Go to A](loop/a)

## A

Goes to B.

1. [Go to B](loop/b)

## B

Goes back to A.

1. [Go to A](loop/a)
";
    let map = map("# S\n\nHas the Loop area.\n", vec![area("loop", cycle)]);
    let graph = Graph::new(&map);
    for start in ["loop/a", "loop/b"] {
        let reached = graph.reachable_from(start);
        assert_eq!(
            reached.iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["loop/a", "loop/b"]
        );
    }
    assert_eq!(check(&map), vec![]);
}

#[test]
fn a_connected_map_has_no_problems() {
    assert_eq!(check(&checkout_map()), vec![]);
}

#[test]
fn unknown_or_entry_link_target_is_a_problem_at_the_step() {
    let broken = CHECKOUT.replace("checkout/lookup", "checkout/missing");
    let m = map(SYSTEM, vec![area("checkout", &broken)]);
    let problems = check(&m);
    assert!(problems.contains(&problem(
        ".rosetta/areas/checkout.md",
        16,
        "link target \"checkout/missing\" is not an operation or data"
    )));

    let to_entry = CHECKOUT.replace("checkout/lookup", "checkout/pay");
    let m = map(SYSTEM, vec![area("checkout", &to_entry)]);
    let problems = check(&m);
    assert!(problems.contains(&problem(
        ".rosetta/areas/checkout.md",
        16,
        "link target \"checkout/pay\" is an entry point, not an operation or data"
    )));
}

#[test]
fn unreachable_operation_is_a_problem_at_its_heading() {
    let named = CHECKOUT.replace("serve Pay.", "serve Pay. Island is alone.");
    let orphaned = format!("{named}\n## Island\n\nNobody links here.\n");
    let map = map(SYSTEM, vec![area("checkout", &orphaned)]);
    assert_eq!(
        check(&map),
        vec![problem(
            ".rosetta/areas/checkout.md",
            29,
            "operation \"checkout/island\" is not reachable from any entry point"
        )]
    );
}

#[test]
fn children_are_sub_areas_then_entry_points_only() {
    let mut checkout = area("checkout", CHECKOUT);
    checkout.areas.push(area(
        "checkout/tax",
        "# Tax\n\nComputes the Rate.\n\n## Rate\n\nWhen tax is needed, look up the rate.\n\n1. Look it up.\n",
    ));
    let map = map(SYSTEM, vec![checkout]);
    let graph = Graph::new(&map);
    let names = |children: Vec<Child>| -> Vec<String> {
        children
            .iter()
            .map(|child| child.name().to_string())
            .collect()
    };
    assert_eq!(names(graph.children(None)), vec!["Checkout"]);
    assert_eq!(
        names(graph.children(Some("checkout"))),
        vec!["Tax", "Pay", "Refund"]
    );
    assert_eq!(names(graph.children(Some("checkout/tax"))), vec!["Rate"]);
    assert!(graph.children(Some("nowhere")).is_empty());
}

#[test]
fn data_reachability_requires_link_from_reachable_entry_or_operation() {
    let checkout_src = "# Checkout

Checkout opens at Pay.

## Pay

When the [order](data/order) checks out, pay for it.

1. Read the [order](data/order).
";
    let data = data_file(
        "orders",
        "# Orders\n\n## Order\n\nOne order.\n\n- [Line item](data/line-item)\n\n## Line item\n\nOne item.\n",
    );
    let map = map_with_data(SYSTEM, vec![area("checkout", checkout_src)], data);
    // `data/line-item` is only listed as a part of `data/order`; no entry/operation links to it.
    assert_eq!(
        check(&map),
        vec![problem(
            ".rosetta/data/orders.md",
            9,
            "data \"data/line-item\" is not linked from any reachable entry point or operation"
        )]
    );
}

#[test]
fn entry_without_steps_and_operation_with_steps_without_operation_link_are_problems() {
    let src = "# Checkout

Checkout opens at Pay.

## Pay

When the cart checks out, charge the card.

## Helper

Does one thing, yet has steps without linking an operation.

1. Read the table.
";
    let map = map(SYSTEM, vec![area("checkout", src)]);
    let problems = check(&map);
    assert_eq!(problems.len(), 3);
    assert!(problems.contains(&problem(
        ".rosetta/areas/checkout.md",
        5,
        "entry point \"checkout/pay\" has no steps"
    )));
    assert!(problems.contains(&problem(
        ".rosetta/areas/checkout.md",
        9,
        "operation \"checkout/helper\" is not reachable from any entry point"
    )));
    assert!(problems.contains(&problem(
        ".rosetta/areas/checkout.md",
        9,
        "operation \"checkout/helper\" has steps that link no operation"
    )));
}

#[test]
fn appears_in_and_part_of_report_incoming_links() {
    let checkout_src = "# Checkout

Checkout opens at Pay.

## Pay

When the [order](data/order) checks out, pay for it.

1. [Validate](checkout/validate) the [order](data/order).

## Validate

Checks each [line item](data/line-item) of the [order](data/order).
";
    let data = data_file(
        "orders",
        "# Orders\n\n## Order\n\nOne order.\n\n- [Line item](data/line-item)\n\n## Line item\n\nOne item.\n",
    );
    let map = map_with_data(SYSTEM, vec![area("checkout", checkout_src)], data);
    assert_eq!(check(&map), vec![]);

    let graph = Graph::new(&map);
    let appears: Vec<&str> = graph
        .appears_in("data/order")
        .into_iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(appears, vec!["checkout/pay", "checkout/validate"]);

    let part_of: Vec<&str> = graph
        .part_of("data/line-item")
        .into_iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(part_of, vec!["data/order"]);
}

#[test]
fn area_with_no_sub_areas_or_entry_points_is_reported_at_line_one() {
    let helper_only = "# Helpers

Just helpers.

## Helper

Helps.

1. Help.
";
    let map = map("# S\n\nHas Helpers.\n", vec![area("helpers", helper_only)]);
    assert_eq!(
        check(&map),
        vec![
            problem(
                ".rosetta/areas/helpers.md",
                5,
                "operation \"helpers/helper\" is not reachable from any entry point"
            ),
            problem(
                ".rosetta/areas/helpers.md",
                5,
                "operation \"helpers/helper\" has steps that link no operation"
            ),
            problem(
                ".rosetta/areas/helpers.md",
                1,
                "area \"helpers\" has no sub-areas or entry points"
            ),
        ]
    );
}

#[test]
fn parent_area_with_only_a_sub_area_is_not_reported_empty() {
    let mut parent = area("parent", "# Parent\n\nContains Child.\n");
    parent.areas.push(area(
        "parent/child",
        "# Child\n\nOpens at Go.\n\n## Go\n\nWhen started, go.\n\n1. Go.\n",
    ));
    let map = map("# S\n\nHas Parent.\n", vec![parent]);
    assert_eq!(check(&map), vec![]);
}

#[test]
fn prose_naming_a_child_passes_in_any_case() {
    let map = map(
        "# S\n\nOPEN THE CHECKOUT AREA.\n",
        vec![area("checkout", CHECKOUT)],
    );
    assert_eq!(check(&map), vec![]);
}

#[test]
fn prose_missing_a_child_is_a_problem_at_line_one() {
    let silent = CHECKOUT.replace(
        "Checkout takes payment. Open Pay to start, and Refund to undo. Validate and Lookup serve Pay.",
        "Money moves here.",
    );
    let map = map("# S\n\nNothing named.\n", vec![area("checkout", &silent)]);
    assert_eq!(
        check(&map),
        vec![
            problem(
                ".rosetta/system.md",
                1,
                "prose does not name child \"Checkout\""
            ),
            problem(
                ".rosetta/areas/checkout.md",
                1,
                "prose does not name child \"Pay\""
            ),
            problem(
                ".rosetta/areas/checkout.md",
                1,
                "prose does not name child \"Refund\""
            ),
        ]
    );
}

#[test]
fn unnamed_non_entry_procedure_is_not_a_problem() {
    let silent = CHECKOUT.replace(" Validate and Lookup serve Pay.", " Validate serves Pay.");
    let map = map(SYSTEM, vec![area("checkout", &silent)]);
    assert_eq!(check(&map), vec![]);
}

#[test]
fn repeated_control_block_in_one_page_is_a_problem_at_second_line() {
    let text = "# Checkout

Open Pay.

## Pay

When the cart checks out, charge the card.

1. If the card is expired:
   1. Reject the cart.
2. If the card is blocked:
   1.   Reject   the cart.
";
    let map = map("# S\n\nHas Checkout.\n", vec![area("checkout", text)]);
    assert_eq!(
        check(&map),
        vec![problem(
            ".rosetta/areas/checkout.md",
            11,
            "this block repeats the block at line 9; say its condition once"
        )]
    );
}

#[test]
fn same_condition_with_different_blocks_is_not_a_problem() {
    let text = "# Checkout

Open Pay.

## Pay

When the cart checks out, charge the card.

1. If the card fails:
   1. Reject the cart.
2. If the card fails:
   1. Retry once.
";
    let map = map("# S\n\nHas Checkout.\n", vec![area("checkout", text)]);
    assert_eq!(check(&map), vec![]);
}

#[test]
fn identical_blocks_nested_at_different_depths_give_one_problem() {
    let text = "# Checkout

Open Pay.

## Pay

When the cart checks out, charge the card.

1. If the cart is valid:
   1. If the card is expired:
      1. Reject the cart.
2. If the card is blocked:
   1. Reject the cart.
";
    let map = map("# S\n\nHas Checkout.\n", vec![area("checkout", text)]);
    assert_eq!(
        check(&map),
        vec![problem(
            ".rosetta/areas/checkout.md",
            12,
            "this block repeats the block at line 10; say its condition once"
        )]
    );
}

#[test]
fn block_repeated_across_different_pages_is_not_a_problem() {
    let text = "# Checkout

Open Pay and Refund.

## Pay

When the cart checks out, charge the card.

1. If the card is expired:
   1. Reject the cart.

## Refund

When a refund is requested, return the money.

1. If the card is expired:
   1. Reject the cart.
";
    let map = map("# S\n\nHas Checkout.\n", vec![area("checkout", text)]);
    assert_eq!(check(&map), vec![]);
}

#[test]
fn system_with_no_areas_is_a_problem_unless_waiting() {
    let m = map("# S\n\nA small system.\n", vec![]);
    assert_eq!(
        check(&m),
        vec![problem(
            ".rosetta/system.md",
            1,
            "the system has no areas; write an area for each part of the system"
        )]
    );

    let waiting = map("# <System name>\n\nTemplate.\n", vec![]);
    assert!(waiting.is_waiting());
    assert_eq!(check(&waiting), vec![]);
}
