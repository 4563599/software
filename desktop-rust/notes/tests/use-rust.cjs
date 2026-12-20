// Preloaded by compatibility.py for the existing browser and relay fixtures.
// Redirect only their disposable desktop.cjs process to the Rust binary.
const childProcess = require("node:child_process");
const path = require("node:path");
const original = childProcess.spawn;
const legacy = path.resolve(process.env.DESKTOP_SOURCE_DIR, "t-notes/client/desktop.cjs");

childProcess.spawn = function (program, args, options) {
    if (program === process.execPath && args?.length === 1 && path.resolve(args[0]) === legacy) {
        const env = options.env;
        const relative = path.relative(process.env.TNOTES_TEST_ROOT, env.TNOTES_DATA);
        if (!relative || relative.startsWith("..") || path.isAbsolute(relative) || !env.TNOTES_CONFIG) {
            throw Error("Fixture must use an isolated vault");
        }
        return original(process.env.TNOTES_TEST_BIN, [], options);
    }
    return original(program, args, options);
};
