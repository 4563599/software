package com.demo.k20

/**
 * K20 数字没有隐式转换
 * 场景：算视频时长、文件大小时，数字悄悄溢出，结果变成负数。
 * 看什么：不写清楚会算错；各种转换遇到特殊情况的结果。
 */
fun main() {
    val i: Int = 1
    println("== 要自己写清楚 ==")
    println("  val l: Long = i          编译报错")
    // ① 要自己写 toLong()
    println("  val l: Long = i.toLong() → ${i.toLong()}")
    println("  val l: Long = 1          直接写数字可以 → ${1L}")
    println("  1L + 2                   可以，结果是 ${(1L + 2)::class.simpleName}")

    println("\n== 为什么不自动转：看着一样，其实不相等 ==")
    val a: Any = 1; val b: Any = 1L
    // ② 都是 1，装箱后却不相等
    println("  装箱后 1 == 1L → ${a == b}   （一个是 ${a.javaClass.simpleName}，一个是 ${b.javaClass.simpleName}）")

    println("\n== 最常见的错：先乘后转 ==")
    val days = 30
    // ③ 错：先按 Int 乘，已经溢出了，再转也没用
    val wrong: Long = (days * 24 * 60 * 60 * 1000).toLong()
    // ④ 关键：第一个数先变成 Long，后面都按 Long 算
    val right: Long = days.toLong() * 24 * 60 * 60 * 1000
    println("  30 天是多少毫秒：先乘后转 $wrong ×，先转后乘 $right √")

    println("\n== 各种转换 ==")
    // ⑤ 各种转换，看结果是不是你以为的
    println("  3.9.toInt()           ${3.9.toInt()}     直接去掉小数")
    println("  Math.round(3.9)       ${Math.round(3.9)}     四舍五入")
    println("  300.toByte()          ${300.toByte()}    放不下，变成别的数，也不报错")
    println("  '5'.code              ${'5'.code}    字符的编号")
    println("  '5'.digitToInt()      ${'5'.digitToInt()}     真正的数字")
    println("  \"12a\".toIntOrNull()   ${"12a".toIntOrNull()}  转不了就是 null，推荐")
    println("  \"12a\".toInt()         " + try { "12a".toInt() } catch (e: NumberFormatException) { "崩溃 NumberFormatException" })
    println("  0.1 + 0.2             ${0.1 + 0.2}，算钱要用 BigDecimal 或者用“分”做单位")
}
