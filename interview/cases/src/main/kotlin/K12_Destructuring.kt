package com.demo.k12

/**
 * K12 解构
 * 场景：遍历成绩表，把名字和分数分别拿出来。
 * 看什么：各种能解构的地方；给类中间加一个字段之后，解构悄悄错位。
 */
data class UserV1(val name: String, val city: String)
// 后来有人在中间加了一个字段
data class UserV2(val name: String, val phone: String, val city: String)

// 普通类自己加上这两个方法，也能解构
class Point(val x: Int, val y: Int) {
    operator fun component1() = x
    operator fun component2() = y
}

fun main() {
    println("== 好用的地方 ==")
    // ① 遍历 Map，一次拿到 key 和 value
    for ((name, score) in mapOf("小明" to 90, "小红" to 95)) println("  $name $score 分")
    // ② 带下标遍历
    for ((index, name) in listOf("甲", "乙").withIndex()) println("  第 $index 个是 $name")
    // ③ 一次分成两堆
    val (pass, fail) = listOf(90, 50, 70, 30).partition { it >= 60 }
    println("  及格 $pass，不及格 $fail")
    // ④ 列表也能拆，前 5 个可以
    val (year, month, day) = "2026-12-23".split("-")
    println("  $year 年 $month 月 $day 日")
    // ⑤ 普通类，自己写了 component1、component2
    val (x, y) = Point(3, 4)
    println("  普通类也可以：$x, $y")
    // ⑥ 不要的用下划线
    val (_, second) = "a" to "b"
    println("  只要第二个：$second")

    println("\n== 坑：按位置，不按名字 ==")
    // ⑦ 原来只有名字和城市
    val (name, city) = UserV1("小明", "深圳")
    println("  原来：name=$name，city=$city")
    // ⑧ 中间加了电话：这行代码没改，编译也没报错
    val (name2, city2) = UserV2("小明", "13800000000", "深圳")
    println("  中间加了字段之后：name=$name2，city=$city2   ← 城市变成了电话")

    println("\n结论：两三个意思明显的用解构；字段多、以后会变的类，写 user.city。")
}
