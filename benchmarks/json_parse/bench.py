import json

def main() -> None:
    payload = '{"id":"pet-42","name":"Luna","category":"cat","price_cents":12500,"available":true}'
    total = 0
    for _ in range(20_000):
        obj = json.loads(payload)
        total += obj["price_cents"]
    print(total)

if __name__ == "__main__":
    main()
