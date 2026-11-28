# What a Test Checks

A test earns its run time by failing when the behaviour its name states breaks, and only then. A test that fails when someone adds an unrelated feature is a _change detector_: it catches no bug, and it costs every later change a fix. Read this before you write, change, or delete a test.

Structure every test as Given/When/Then with the `gwt-tester` skill.

## Assert what the name says

Each `Then` checks the claim in its own name, and nothing that another feature owns.

| The test says                                     | Assert                                                     | Not                                                  |
| ------------------------------------------------- | ---------------------------------------------------------- | ---------------------------------------------------- |
| A status added after Doing appears right after it | the index of the new status is the index of `Doing` plus 1 | the workflow's whole status list equals a fixed list |
| `ornotes show` prints the entry's status          | the output contains the status                             | the whole output equals a fixed string               |
| A deleted entry is left out of the session's list | the listed IDs don't contain the deleted entry's ID        | the whole list                                       |

Use a contains check, an order comparison, or a filter to the items under test before an equality check.

## Pin a whole list only where the list is the contract

Some lists must fail on any addition, because an addition needs a person to review it. Pin these exactly, and say why in the test's name or a comment, so the agent whose change fails it reviews the addition and doesn't just append it:

- the commands, flags, and machine-readable output fields the CLI offers agents, which agents depend on;
- the fields an export returns;
- the network origins OR Notes may reach, which the offline-only decision limits to update checks and downloads.

## Delete the tests of a removed feature

When you remove a feature, delete its tests. A new test that the removed thing stays gone guards nothing. The exception is an absence that protects privacy, access, or an owner decision in [product-decisions.md](../product-decisions.md): that check belongs with the rule, named for the rule.

## Run the tests your change could fail

Before you add an item beside others, search the tests for the names of its neighbours and run every file that names them.

## Write Given/When/Then in Rust

Rust's test harness has no suite blocks, so modules stand in for them:

- A `given_<subject>_with_<condition>` module holds a scenario. A `setup()` function in it builds the shared context: a temporary data folder, a workspace, test data.
- A `when_<action>` module inside it holds one action. An `act()` function in it calls `setup()` and runs the action once, returning what the `Then` tests check.
- Each `#[test] fn then_<outcome>()` calls `act()` and only asserts.
- A `When` with one `Then` collapses to one test, `fn when_<action>_then_<outcome>()`, which may run the action in its body.
- A scenario with no action skips the `when_` module and puts `then_` tests in the `given_` module.
- Nesting stops at `given_` module, `when_` module, `then_` test.

```rust
mod given_a_workspace_with_the_baseline {
    use super::*;

    fn setup() -> TestWorkspace {
        TestWorkspace::init()
    }

    mod when_an_entry_is_added {
        use super::*;

        fn act() -> Entry {
            let workspace = setup();
            workspace.add_entry("Ship the CLI", "work")
        }

        #[test]
        fn then_it_starts_in_the_first_status() {
            assert_eq!(act().status, "todo");
        }
    }
}
```

Utilities used by one test file go at the bottom of that file. Utilities shared by several test files of a crate go in its `tests/support/` folder, which each test file loads with `mod support;`. Every test that touches storage sets `ORNOTES_DATA_DIR`, and every test that installs the skill sets `CLAUDE_CONFIG_DIR`, to a temporary folder, so no test reads or writes real data.
