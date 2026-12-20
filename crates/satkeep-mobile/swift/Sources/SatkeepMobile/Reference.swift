import Foundation

/// satkeep-savings' reference file: what Savings gives for known public keys.
/// See that crate's README.
struct Reference: Decodable {
    struct Wallet: Decodable {
        var keys: Keys
        var shape: String
        var descriptor: String
        var receive: [String]
        var change: [String]

        private enum CodingKeys: String, CodingKey { case shape, descriptor, receive, change }

        init(from decoder: Decoder) throws {
            keys = try Keys(from: decoder)
            let fields = try decoder.container(keyedBy: CodingKeys.self)
            shape = try fields.decode(String.self, forKey: .shape)
            descriptor = try fields.decode(String.self, forKey: .descriptor)
            receive = try fields.decode([String].self, forKey: .receive)
            change = try fields.decode([String].self, forKey: .change)
        }
    }

    struct Refused: Decodable {
        var keys: Keys
        var refusal: String
        var about: [String]

        private enum CodingKeys: String, CodingKey { case refusal, about }

        init(from decoder: Decoder) throws {
            keys = try Keys(from: decoder)
            let fields = try decoder.container(keyedBy: CodingKeys.self)
            refusal = try fields.decode(String.self, forKey: .refusal)
            about = try fields.decode([String].self, forKey: .about)
        }
    }

    /// What one call is given: public keys, and the heir delay in blocks.
    struct Keys: Decodable {
        var phone: String
        var device: String
        var helper: String
        var heir: String?
        var heirDelay: UInt16?

        private enum CodingKeys: String, CodingKey {
            case phone, device, helper, heir
            case heirDelay = "heir_delay"
        }
    }

    var network: String
    var wallets: [Wallet]
    var refused: [Refused]

    /// The copy this package holds.
    static func bundled() throws -> Reference {
        guard let url = Bundle.module.url(forResource: "savings-addresses", withExtension: "json") else {
            throw SavingsRulesCheckError.referenceFileMissing
        }
        return try read(Data(contentsOf: url))
    }

    static func read(_ data: Data) throws -> Reference {
        do {
            return try JSONDecoder().decode(Reference.self, from: data)
        } catch {
            throw SavingsRulesCheckError.referenceFileUnreadable
        }
    }
}
