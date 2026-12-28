package com.demo.testing;

/** 案例 U01 要测试的类：算电费 */
public class Price {
    /** 前 60 分钟免停车费，之后每小时 5 元，不满 1 小时按 1 小时算；每度电 1.5 元 */
    public static double total(double kwh, int minutes) {
        if (kwh < 0 || minutes < 0) throw new IllegalArgumentException("不能是负数");
        // 试试去掉 + 59，再运行 run.bat U01，看哪一条会报错
        int hours = minutes <= 60 ? 0 : (minutes - 60 + 59) / 60;
        return kwh * 1.5 + hours * 5;
    }
}
