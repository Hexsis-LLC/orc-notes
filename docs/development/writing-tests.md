# What a Test Checks

A test earns its run time by failing when the behaviour its name states breaks, and only then. A test that fails when someone adds an unrelated feature is a _change detector_: it catches no bug, and it costs every later change a fix. Read this before you write, change, or delete a test.

Structure every test as Given/When/Then with the `gwt-tester` skill.

## Assert what the name says

Each `Then` checks the claim in its own name, and nothing that another feature owns.

| The test says                                     | Assert                                                     | Not                                                  |
| ------------------------------------------------- | ---------------------------------------------------------- | ---------------------------------------------------- |
| A status added after Doing appears right after it | the index of the new status is the index of `Doing` plus 1 | the workflow's whole status list equals a fixed list |
| `orcnotes show` prints the entry's status         | the output contains the status                             | the whole output equals a fixed string               |
| A deleted entry is left out of the session's list | the listed IDs don't contain the deleted entry's ID        | the whole list                                       |

Use a contains check, an order comparison, or a filter to the items under test before an equality check.

## Pin a whole list only where the list is the contract

Some lists must fail on any addition, because an addition needs a person to review it. Pin these exactly, and say why in the test's name or a comment, so the agent whose change fails it reviews the addition and doesn't just append it:

- the commands, flags, and machine-readable output fields the CLI offers agents, which agents depend on;
- the fields an export returns;
- the network origins Orc Notes may reach, which the offline-only decision limits to update checks and downloads, and the sync service a machine is connected to.

## Don't depend on how fast the machine is

A slow CI runner takes seconds over what takes your machine none. Have the setup make the state a test needs certain, and never race for it, such as by ending a process and hoping it was partway through. A test that compares what two runs print takes the ages and times out of both first, since they move on between the runs.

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

Utilities used by one test file go at the bottom of that file. Utilities shared by several test files of a crate go in its `tests/support/` folder, which each test file loads with `mod support;`. Every test that touches storage sets `ORCNOTES_DATA_DIR`, and every test that installs the skill sets `CLAUDE_CONFIG_DIR`, to a temporary folder, so no test reads or writes real data. A test that runs the built CLI itself, not through `support::Env`, also sets `HOME` and, for Windows, `USERPROFILE` to a temporary folder: no test runs it with the real home, or with none. The tests of what an account's home refuses name a made-up one with `ORCNOTES_TEST_ACCOUNT_HOME`, which only a debug build reads.

## Write Given/When/Then in Vitest

The desktop app's front-end tests use Vitest, with jsdom and `@testing-library/svelte` for components. Vitest has suite blocks, so the structure maps onto them directly:

- `describe('Given …')` holds a scenario. A `beforeEach` in it builds the shared context: the mocked IPC, seeded data, a rendered component.
- `describe('When …')` inside it holds one action, run once in a `beforeEach` or in each test.
- Each `it('Then …')` only asserts.
- A `When` with one `Then` may collapse into `it('When …, then …')`.
- Nesting stops at `Given`, `When`, `Then`.

```ts
describe('Given a workspace with one entry needing the human', () => {
	beforeEach(() => mockCommands({ waiting_on_you: oneWaitingEntry }));

	describe('When Waiting on you opens', () => {
		beforeEach(() => render(WaitingOnYou));

		it('Then it lists the entry under its workspace', async () => {
			expect(await screen.findByText('Deploy the docs')).toBeTruthy();
		});
	});
});
```

Find elements the way a person would, by role, label, or text, and not by class names or the DOM's shape, so a markup change that keeps the behaviour doesn't fail the test. Front-end tests never reach the backend: they mock Tauri's IPC with `@tauri-apps/api/mocks`, through the shared helpers in `apps/desktop/src/lib/api`. Test files sit beside the code they test as `<name>.test.ts`.

## Write Given/When/Then in Playwright

The desktop app's layout tests (`apps/desktop/tests/layout/`) use Playwright's `test.describe` and `test`, mapped as in Vitest:

- `test.describe('Given …')` holds a scenario, often a view on a platform at a width. Its `test.beforeEach` opens the page with `openView` from `support/open.ts`, which loads the dev fixtures as that platform reports them and waits for data, fonts, and the first layout.
- `test.describe('When …')` holds one action, run in a `test.beforeEach`: a click, a key, a resize.
- Each `test('Then …')` only asserts. A `When` with one `Then` collapses into `test('When …, then …')`, with the action in its body.

```ts
test.describe('Given the list on linux at 640 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', 'linux', 640));

	test.describe('When the Menu button is pressed', () => {
		test.beforeEach(async ({ page }) => {
			await toolbarMenu(page).click();
		});

		test('Then Open reference has focus', async ({ page }) => {
			await expect(page.getByRole('textbox', { name: 'Open reference' })).toBeFocused();
		});
	});
});
```

Find elements by role, label, or text, as in Vitest. A layout test may measure boxes, since geometry is what it checks, but it asserts the claim in its name, such as "the field is centred on the toolbar's line", not a whole set of coordinates. Put helpers shared by several files in `tests/layout/support/`.

## Test Tauri commands

The desktop app's commands are plain Rust functions over the app state, wrapped by thin `#[tauri::command]` functions. Test the plain functions, and the wrappers through `tauri::test`'s mock runtime, with the same Given/When/Then modules as any Rust test.

- Each test builds its state with `tests/support`: a temporary data folder seeded through `orcnotes-core`'s read-write store, and a fixed host, whose home folder, Claude Code's folder inside it, and accounts' homes are made up from another temporary folder, and whose CLI isn't found. It then runs the command over the app's read-only store. No test runs the login shell or the installed `orcnotes`, or reads a real skill folder; `tests/isolation.rs` fails if a test names the system host, the real data folder, or the environment variables they read, and `task check` runs these tests through `scripts/test-desktop.sh`, with `HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `GROK_HOME`, `ORCNOTES_DATA_DIR`, and `SHELL` pointing inside a file, so code that still reaches one fails.
- A test that a command doesn't write checks the database's `data_version`, row counts, and newest version ID before and after.
- The command list, the granted permissions, and the CSP's origins are contract lists: pin them exactly, as [Pin a whole list only where the list is the contract](#pin-a-whole-list-only-where-the-list-is-the-contract) says, with a comment that an addition needs review against [ADR 0007](../adr/0007-desktop-app-read-only-boundary.md).
