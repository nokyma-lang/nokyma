from cron_field import expand_cron_field


def test_cron() -> None:
    assert expand_cron_field("*/15", 0, 59) == [0, 15, 30, 45]
    assert expand_cron_field("5,1-3,2", 0, 10) == [1, 2, 3, 5]
    assert expand_cron_field("*/0", 0, 59) == []
    assert expand_cron_field("60", 0, 59) == []
