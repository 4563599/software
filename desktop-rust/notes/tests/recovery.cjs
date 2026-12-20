// The current UI reports failed saves in the error log. Older test scripts wait for a toast.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { chromium } = require(require.resolve("playwright", { paths: [process.env.DESKTOP_SOURCE_DIR] }));
const [port, work] = process.argv.slice(2);
const ready = name => fs.writeFileSync(path.join(work, name), "ready");
const draft = "QA draft survives a local backend outage";

async function waitFor(name) {
    const until = Date.now() + 20000;
    while (!fs.existsSync(path.join(work, name))) {
        if (Date.now() > until) throw Error("Missing fixture marker " + name);
        await new Promise(resolve => setTimeout(resolve, 100));
    }
}

async function run() {
    const browser = await chromium.launch({headless: true, channel: "chrome"});
    try {
        const page = await browser.newPage();
        const synced = () => page.waitForFunction(() => document.querySelector("#sync-label").textContent.startsWith("已同步"));
        await page.goto("http://127.0.0.1:" + port);
        await page.waitForFunction(() => !document.querySelector("#auth-submit").disabled);
        await page.locator("#username").fill("qa-vault");
        await page.locator("#master").fill("QA-passphrase-only-2026");
        await page.locator("#remember").uncheck();
        ready("page-ready");
        await waitFor("agent-restarted");
        await page.locator("#auth-submit").click();
        await page.locator("#workspace").waitFor({state: "visible"});
        await synced();
        assert(await page.locator("#edit-fields").isHidden());
        await page.locator("#recent-list .record").filter({hasText:"Cross-device QA note"}).first().locator(".record-open").click();
        await page.locator("#edit").click();
        await page.locator("#body").fill(draft);
        ready("draft-ready");
        await waitFor("backend-down");
        await page.locator("#save").click();
        await page.locator("#error-log.open").waitFor();
        assert(await page.locator("#edit-fields").isVisible());
        assert.equal(await page.locator("#body").inputValue(), draft);
        ready("failed-save-confirmed");
        await waitFor("backend-recovered");
        await page.locator("#save").click();
        await page.locator("body.quick-list").waitFor();
        await synced();
        await page.locator("#error-log.open").waitFor({state:"hidden"});
        await page.locator("#recent-list .record").filter({hasText:draft}).first().locator(".record-open").click();
        assert.equal(await page.locator("#read-body").innerText(), draft);
        await page.locator("#lock").click();
        await page.locator("#auth-screen").waitFor({state:"visible"});
        console.log("PASS: login after backend restart, editing during outage and successful draft recovery");
    } finally {
        await browser.close();
    }
}

run().catch(error => { console.error(error); process.exitCode = 1; });
