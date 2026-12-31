package com.demo

import android.content.Context

/** 一个案例。清单在 assets/cases.txt；A 开头的有自己的页面，其他的只有一个 main 方法 */
class Case(val id: String, val group: String, val type: String, val title: String, val see: String, val onlyComputer: String?) {
    val hasPage get() = id[0] == 'A'

    /** 源码在 assets 里的位置 */
    val file get() = if (hasPage) "com/demo/cases/$type.kt" else type.substringAfter("java/").removePrefix("kotlin/")

    /** main 方法在哪个类里 */
    val main get() = if (type.startsWith("kotlin/")) "com.demo.${id.lowercase()}.${file.removeSuffix(".kt")}Kt" else file.removeSuffix(".java").replace('/', '.')

    companion object {
        private var all: List<Case>? = null

        private fun read(context: Context, name: String) = context.assets.open(name).bufferedReader().readLines().map { it.split("\t") }

        fun all(context: Context): List<Case> = all ?: run {
            val reasons = read(context, "computer.txt").filter { it.size == 2 }.associate { it[0] to it[1] }      // 只能在电脑上运行的，和原因
            read(context, "cases.txt").filter { it.size == 5 }.map { Case(it[0], it[1], it[2], it[3], it[4], reasons[it[0]]) }.also { all = it }
        }

        fun find(context: Context, id: String?) = all(context).firstOrNull { it.id.equals(id, true) }
    }
}
