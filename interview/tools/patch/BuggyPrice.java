package com.demo.cases;

/**
 * 案例 A48 的补丁：和 App 里的 BuggyPrice 同名，把少除的 60 补上。
 * 已经编译成 app/src/main/assets/patch.dex。想自己改：
 *   javac --release 8 -d out BuggyPrice.java
 *   d8 --min-api 24 --output . out/com/demo/cases/BuggyPrice.class      （d8 在 SDK 的 build-tools 里）
 *   把得到的 classes.dex 改名 patch.dex，放进 assets，重新安装
 */
public class BuggyPrice {
    public final String total(int power, int minutes) {
        return power * minutes / 60 + " 度（来自补丁）";
    }
}
