//! Every text of the window, in the five languages. They all go through `l`, which takes exactly five, so a missing one does not compile.
//! The signs on the keys, the names of functions, units, words and bases are the same everywhere, as in the design.
use crate::expr::Op;
use crate::model::Mode;

fn l(ru: &'static str, en: &'static str, ja: &'static str, pt: &'static str, zh: &'static str) -> &'static str {
    t!(ru, en, ja: ja, pt: pt, zh: zh)
}

pub fn app() -> &'static str {
    l("Калькулятор", "Calculator", "電卓", "Calculadora", "计算器")
}

pub fn mode(m: Mode) -> &'static str {
    match m {
        Mode::Std => l("Обычный", "Standard", "標準", "Padrão", "标准"),
        Mode::Sci => l("Инженерный", "Scientific", "関数電卓", "Científica", "科学"),
        Mode::Prog => l("Программист", "Programmer", "プログラマー", "Programador", "程序员"),
        Mode::Conv => l("Конвертер", "Converter", "単位変換", "Conversor", "换算器"),
    }
}

pub fn category(i: usize) -> &'static str {
    match i {
        0 => l("Длина", "Length", "長さ", "Comprimento", "长度"),
        1 => l("Масса", "Mass", "質量", "Massa", "质量"),
        2 => l("Данные", "Data", "データ", "Dados", "数据"),
        3 => l("Скорость", "Speed", "速度", "Velocidade", "速度"),
        4 => l("Площадь", "Area", "面積", "Área", "面积"),
        _ => l("Температура", "Temperature", "温度", "Temperatura", "温度"),
    }
}

pub fn cannot() -> &'static str {
    l("Не удаётся вычислить", "Can’t calculate that", "計算できません", "Não é possível calcular", "无法计算")
}
pub fn history() -> &'static str {
    l("История", "History", "履歴", "Histórico", "历史记录")
}
pub fn clear() -> &'static str {
    l("Очистить", "Clear", "クリア", "Limpar", "清除")
}
pub fn reuse() -> &'static str {
    l("Вернуть результат в поле", "Put the result back", "結果を入力欄に戻す", "Usar o resultado de novo", "将结果放回输入框")
}
pub fn no_history() -> &'static str {
    l("Здесь появятся вычисления", "Your calculations show up here", "計算の履歴がここに表示されます", "Seus cálculos aparecem aqui", "计算记录会显示在这里")
}
pub fn minimize() -> &'static str {
    l("Свернуть", "Minimize", "最小化", "Minimizar", "最小化")
}
pub fn close() -> &'static str {
    l("Закрыть", "Close", "閉じる", "Fechar", "关闭")
}
pub fn memory() -> &'static str {
    l("Память", "Memory", "メモリ", "Memória", "存储器")
}
pub fn mem_add() -> &'static str {
    l("Прибавить к памяти", "Add to memory", "メモリに加算", "Somar à memória", "加到存储器")
}
pub fn mem_sub() -> &'static str {
    l("Вычесть из памяти", "Subtract from memory", "メモリから減算", "Subtrair da memória", "从存储器中减去")
}
pub fn mem_recall() -> &'static str {
    l("Вставить из памяти", "Recall", "メモリを呼び出す", "Recuperar da memória", "读取存储器")
}
pub fn mem_clear() -> &'static str {
    l("Очистить память", "Clear memory", "メモリをクリア", "Limpar a memória", "清除存储器")
}
pub fn copy() -> &'static str {
    l("Копировать", "Copy", "コピー", "Copiar", "复制")
}
pub fn copy_grouped() -> &'static str {
    l("Копировать с разделителями разрядов", "Copy with digit grouping", "桁区切り付きでコピー", "Copiar com separadores de milhar", "复制（带数字分组）")
}
pub fn paste() -> &'static str {
    l("Вставить", "Paste", "貼り付け", "Colar", "粘贴")
}
pub fn backspace() -> &'static str {
    l("Стереть", "Backspace", "1 文字削除", "Apagar", "退格")
}
pub fn swap() -> &'static str {
    l("Поменять местами", "Swap units", "単位を入れ替える", "Trocar as unidades", "交换单位")
}
pub fn degrees() -> &'static str {
    l("Градусы", "Degrees", "度", "Graus", "角度")
}
pub fn radians() -> &'static str {
    l("Радианы", "Radians", "ラジアン", "Radianos", "弧度")
}
pub fn sign() -> &'static str {
    l("Сменить знак", "Change sign", "符号を反転", "Trocar o sinal", "改变符号")
}
pub fn percent() -> &'static str {
    l("Процент", "Percent", "パーセント", "Porcentagem", "百分比")
}
pub fn point() -> &'static str {
    l("Десятичный разделитель", "Decimal point", "小数点", "Separador decimal", "小数点")
}
pub fn equals() -> &'static str {
    l("Равно", "Equals", "イコール", "Igual", "等于")
}
pub fn root() -> &'static str {
    l("Корень", "Square root", "平方根", "Raiz quadrada", "平方根")
}
pub fn square() -> &'static str {
    l("Квадрат", "Square", "2 乗", "Quadrado", "平方")
}
pub fn reciprocal() -> &'static str {
    l("Обратное", "Reciprocal", "逆数", "Inverso", "倒数")
}
pub fn absolute() -> &'static str {
    l("Модуль", "Absolute value", "絶対値", "Valor absoluto", "绝对值")
}
pub fn factorial() -> &'static str {
    l("Факториал", "Factorial", "階乗", "Fatorial", "阶乘")
}
pub fn not() -> &'static str {
    l("Инверсия", "Bitwise not", "ビット反転", "Negação bit a bit", "按位取反")
}

/// The name of an operator whose key has only its sign; empty when the key says it.
pub fn op(o: Op) -> &'static str {
    match o {
        Op::Add => l("Плюс", "Plus", "足す", "Mais", "加"),
        Op::Sub => l("Минус", "Minus", "引く", "Menos", "减"),
        Op::Mul => l("Умножить", "Multiply", "掛ける", "Multiplicar", "乘"),
        Op::Div => l("Разделить", "Divide", "割る", "Dividir", "除"),
        Op::Pow => l("Степень", "Power", "べき乗", "Potência", "乘方"),
        Op::Mod => l("Остаток", "Remainder", "剰余", "Resto", "余数"),
        Op::Shl => l("Сдвиг влево", "Shift left", "左シフト", "Deslocar à esquerda", "左移"),
        Op::Shr => l("Сдвиг вправо", "Shift right", "右シフト", "Deslocar à direita", "右移"),
        _ => "",
    }
}
