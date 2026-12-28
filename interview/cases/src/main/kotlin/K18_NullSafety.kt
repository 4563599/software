package com.demo.k18

/**
 * K18 安全地处理可空类型
 * 场景：显示用户所在的城市。用户可能没登录，可能没填地址。
 * 看什么：同样三个用户，!! 会崩，其他写法不会；每个符号遇到空时的结果。
 */
class Address(val city: String?)
class User(val name: String, val address: Address?)

// 一层层判断，漏一个就崩
fun javaStyle(user: User?): String {
    if (user != null) { if (user.address != null) { if (user.address.city != null) return user.address.city } }
    return "未知"
}

// 关键：?. 遇到空就停，?: 给默认值
fun kotlinStyle(user: User?) = user?.address?.city ?: "未知"

// 每个 !! 都是一颗雷
fun dangerous(user: User?) = user!!.address!!.city!!

fun submit(user: User?): String {
    // 关键：为空就提前结束，后面 name 一定不为空
    val name = user?.name ?: return "没有登录，不提交"
    return "提交：$name，${name.length} 个字"
}

class Page {
    var user: User? = null
    lateinit var title: String
    fun show(): String {
        // if (user != null) user.name                       // 编译报错：user 是 var，判断完可能又被别人改成空
        // 先取出来存成局部变量，就安全了
        val now = user ?: return "空页面"
        return now.name
    }
    fun ready() = ::title.isInitialized
}

fun main() {
    val users = listOf("完整" to User("小明", Address("深圳")), "没填地址" to User("小红", null), "没登录" to null)
    println("== 三个用户，三种写法 ==")
    for ((kind, user) in users) {
        val risky = try { dangerous(user) } catch (e: NullPointerException) { "崩溃！" }
        // ① 同一个用户，三种写法放在一起比
        println("  $kind：一层层判断=${javaStyle(user)}，?. 和 ?: =${kotlinStyle(user)}，!! =$risky")
    }

    println("\n== 为空就提前结束 ==")
    // ② 没有登录，直接提前结束
    println("  ${submit(users[0].second)}\n  ${submit(null)}")

    println("\n== 其他好用的 ==")
    val text: Any = 123
    // ③ 转不了就是空，不会崩
    println("  as? 转不了就是空，不会崩：${text as? String}")
    println("  去掉列表里的空：${listOf("a", null, "b").filterNotNull()}")
    println("  isNullOrBlank：${listOf(null, "", " ", "a").map { it.isNullOrBlank() }}")

    println("\n== 仍然会空指针的地方 ==")
    val page = Page()
    // ④ lateinit 没赋值就用，一样会崩
    println("  lateinit 没赋值就用：" + try { page.title } catch (e: UninitializedPropertyAccessException) { "崩溃 ${e::class.simpleName}" })
    println("  用之前可以先问 isInitialized：${page.ready()}")
    println("  Java 传来的 null：看案例 K11")
}
