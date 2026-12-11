import sys

# Read valid vnums
vnums = set()
with open('../../conf/item_names.txt', 'r', encoding='ISO-8859-9', errors='ignore') as f:
    for line in f:
        parts = line.strip().split('\t')
        if parts and parts[0].isdigit():
            vnums.add(parts[0])

def clean_file(filename):
    print("Cleaning " + filename)
    with open(filename, 'r', encoding='ISO-8859-9', errors='ignore') as f:
        lines = f.readlines()
    
    with open(filename, 'w', encoding='ISO-8859-9', errors='ignore') as f:
        for line in lines:
            parts = line.strip().split()
            # Basic heuristic: if it has at least 3 parts, starts with number, second is number.
            if len(parts) >= 3 and parts[0].isdigit() and parts[1].isdigit():
                vnum = parts[1]
                if vnum not in vnums:
                    print("Removed item " + vnum)
                    continue
            f.write(line)

clean_file('special_item_group.txt')
clean_file('mob_drop_item.txt')
