package com.demo.k05

/**
 * K05 data class
 * 场景：接口返回的用户信息，要比较、打印、改其中一个字段。
 * 看什么：只多写一个 data，比较、打印、复制就都有了；还有三个容易踩的坑。
 */
class Normal(val name: String, val age: Int)
data class User(val name: String, val age: Int)

// 坑 1：写在类里面的不参与比较
data class Page(val title: String) { var scroll = 0 }
// 坑 2：copy 是浅拷贝
data class Team(val name: String, val people: MutableList<String>)

fun main() {
    println("== 加不加 data 的区别 ==")
    // ① 同样的内容，只差一个 data
    println("  比较  普通类 ${Normal("小明", 18) == Normal("小明", 18)}，data ${User("小明", 18) == User("小明", 18)}")
    println("  打印  普通类 ${Normal("小明", 18).toString().replace(Regex("@.*"), "@一串数字")}，data ${User("小明", 18)}")
    println("  去重  普通类 ${setOf(Normal("小明", 18), Normal("小明", 18)).size} 个，data ${setOf(User("小明", 18), User("小明", 18)).size} 个")

    println("\n== copy：复制一份，只改一个字段 ==")
    val old = User("小明", 18)
    // ② 关键：旧的不动，适合做界面状态
    val new = old.copy(age = 19)
    println("  旧 $old，新 $new")

    println("\n== 解构 ==")
    // ③ 一行拆成两个变量
    val (name, age) = new
    println("  name=$name，age=$age，其实是 component1()=${new.component1()}、component2()=${new.component2()}")

    println("\n== 坑 1：类里面写的字段不算 ==")
    // ④ scroll 写在括号外面，不参与比较
    val a = Page("首页").apply { scroll = 0 }
    val b = Page("首页").apply { scroll = 500 }
    println("  scroll 不同，却相等：${a == b}")

    println("\n== 坑 2：copy 是浅拷贝 ==")
    val team = Team("一队", mutableListOf("小明"))
    val second = team.copy(name = "二队")
    // ⑤ 只改二队，可是两队共用一个列表
    second.people += "小红"
    println("  给二队加人，一队也多了：${team.people}")
    println("  列表用只读的 List，并且写 copy(people = people + \"小红\")，就没这个问题")

    println("\n== 坑 3：解构按位置，不按名字 ==")
    // ⑥ 写反了，编译器不报错
    val (age2, name2) = User("小明", 18)
    println("  age2=$age2，name2=$name2")
}
